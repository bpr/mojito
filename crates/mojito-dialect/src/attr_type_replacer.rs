//! The replacement of an op's types and parameters, MLIR's
//! `AttrTypeReplacer`.
//!
//! [`replace_regions`] walks the regions of an op and replaces every value
//! type and every part an attribute holds, by the policy a client gives as
//! a [`Replacement`]: a call's binding of its callee's parameters
//! ([`Instantiation`], which `transforms::instantiation` applies to a
//! cloned generator), or the move of a closure storage's enclosing binders
//! to its own ([`StorageBinders`], which the emitter applies to each
//! generator it built under the storage, by [`replace_generator`]). The
//! walk over the same parts is `attr_type_walker`'s.

use std::collections::HashMap;

use pliron::basic_block::BasicBlock;
use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::builtin::attributes::{TypeAttr, VecAttr};
use pliron::builtin::types::FunctionType;
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ir::instantiation::Instantiation;
use mojito_ir::storage_binders::StorageBinders;
use mojito_ir::{Const, MirParamArg};
use mojito_types::param_expr::{ParamError, ParamRef};
use mojito_types::types::{
    FieldIndex, IndexAttr, ParamDecl, Ty, TyArg, VariantIndex, settle_symbolic_cast_pointers,
};

use crate::attr_type_walker::{VARIANT_INDEXED, constant_keys, holds_no_part};
use crate::hlcf::ops::{ATTR_KEY_CONDS, ComptimeForOp};
use crate::kgen::call::{FuncSymbolAttr, GetWitnessAttr};
use crate::kgen::conformance::ATTR_KEY_VALUE;
use crate::kgen::constant::{
    ParamConstantOp, constant_of, export_const, export_constant, import_const, import_constant,
    replace_constant,
};
use crate::kgen::func::{export_generator, import_generator};
use crate::kgen::memory::{ATTR_KEY_INDEX, StructGepOp};
use crate::kgen::ops::{ATTR_KEY_FUNCTION_TYPE, FunctionLikeInterface, GeneratorOp};
use crate::kgen::param::{
    ParamAttr, ParamDeclAttr, PayloadBinder, export_key, export_param, import_key, import_param,
};
use crate::kgen::pog::OptionalType;
use crate::kgen::types::GeneratorType;
use crate::mojito::call::{
    CallAttr, CallIndirectAttr, CallParamAttr, CapturesAttr, MethodCallAttr, OptionalParam,
    PayloadParamArg,
};
use crate::mojito::loan::{InvalidateAttr, LoansAttr, PayloadLoan};
use crate::mojito::slot::{
    IntrinsicAttr, PlaceAttr, ProjectAttr, SlotsAttr, TupleMakeAttr, VarAttr, VarStoreAttr,
    VarUseAttr,
};
use crate::pop::memory::index_attr;
use crate::rewriter::region_blocks;
use crate::types::{
    ExportContext, PayloadTyArg, export_ty_args, export_type, import_ty_args, import_type, read,
};

/// What a replacement makes of each kind of part, an error where it cannot
/// close one.
pub trait Replacement {
    /// Whether it replaces the parameters a call's contract declares
    /// ([`Self::param_decls`]).
    const REPLACES_CONTRACTS: bool;

    /// The type of a value, an op's result or a block's argument.
    fn value_ty(&self, ty: &Ty) -> std::result::Result<Ty, ParamError> {
        self.ty(ty)
    }

    /// A type an attribute holds.
    fn ty(&self, ty: &Ty) -> std::result::Result<Ty, ParamError>;
    fn constant(&self, constant: &mut Const) -> std::result::Result<(), ParamError>;
    fn variant_index(&self, index: &mut VariantIndex) -> std::result::Result<(), ParamError>;
    fn field_index(&self, index: &mut FieldIndex) -> std::result::Result<(), ParamError>;
    /// The binder a `comptime for` declares.
    fn binder(&self, binder: &mut ParamRef) -> std::result::Result<(), ParamError>;
    fn ty_arg(&self, arg: &mut TyArg) -> std::result::Result<(), ParamError>;
    fn param_arg(&self, arg: &mut MirParamArg) -> std::result::Result<(), ParamError>;
    /// The parameters a call's contract declares.
    fn param_decls(&self, _: &mut [ParamDecl]) {}
}

/// A call's binding: a value's type is settled before it is instantiated,
/// and a contract's own declarations stay its callee's.
impl Replacement for Instantiation<'_> {
    const REPLACES_CONTRACTS: bool = false;

    fn value_ty(&self, ty: &Ty) -> std::result::Result<Ty, ParamError> {
        self.instantiate(&settle_symbolic_cast_pointers(ty))
    }

    fn ty(&self, ty: &Ty) -> std::result::Result<Ty, ParamError> {
        self.instantiate(ty)
    }

    fn constant(&self, constant: &mut Const) -> std::result::Result<(), ParamError> {
        self.instantiate_constant(constant)
    }

    fn variant_index(&self, index: &mut VariantIndex) -> std::result::Result<(), ParamError> {
        self.instantiate_variant_index(index)
    }

    fn field_index(&self, index: &mut FieldIndex) -> std::result::Result<(), ParamError> {
        self.instantiate_field_index(index)
    }

    fn binder(&self, binder: &mut ParamRef) -> std::result::Result<(), ParamError> {
        self.rename_param_ref(binder)
    }

    fn ty_arg(&self, arg: &mut TyArg) -> std::result::Result<(), ParamError> {
        self.instantiate_ty_arg(arg)
    }

    fn param_arg(&self, arg: &mut MirParamArg) -> std::result::Result<(), ParamError> {
        self.instantiate_param_arg(arg)
    }
}

/// The move of a storage's enclosing binders, which leaves no site open.
impl Replacement for StorageBinders {
    const REPLACES_CONTRACTS: bool = true;

    fn ty(&self, ty: &Ty) -> std::result::Result<Ty, ParamError> {
        Ok(self.moved(ty))
    }

    fn constant(&self, constant: &mut Const) -> std::result::Result<(), ParamError> {
        self.move_constant(constant);
        Ok(())
    }

    fn variant_index(&self, index: &mut VariantIndex) -> std::result::Result<(), ParamError> {
        self.move_variant_index(index);
        Ok(())
    }

    fn field_index(&self, index: &mut FieldIndex) -> std::result::Result<(), ParamError> {
        self.move_field_index(index);
        Ok(())
    }

    fn binder(&self, binder: &mut ParamRef) -> std::result::Result<(), ParamError> {
        self.move_param_ref(binder);
        Ok(())
    }

    fn ty_arg(&self, arg: &mut TyArg) -> std::result::Result<(), ParamError> {
        self.move_ty_arg(arg);
        Ok(())
    }

    fn param_arg(&self, arg: &mut MirParamArg) -> std::result::Result<(), ParamError> {
        self.move_param_arg(arg);
        Ok(())
    }

    fn param_decls(&self, decls: &mut [ParamDecl]) {
        self.move_decls(decls);
    }
}

/// Replace every value type and attribute part of `op`'s regions by
/// `replacement`; the first site it could not close, which keeps its
/// spelling, or `None`.
///
/// # Errors
///
/// A type or expression that does not export or import, and an attribute
/// of a kind the replacer does not list.
pub fn replace_regions(
    ctx: &Context,
    op: Ptr<Operation>,
    params: &ExportContext,
    replacement: &impl Replacement,
) -> Result<Option<ParamError>> {
    let mut replacer = Replacer::new(params, replacement);
    replacer.region_op(ctx, op)?;
    Ok(replacer.refused)
}

/// Replace through the body of `generator` by `replacement`.
///
/// The generator takes the function type its entry block then has. Its
/// signature is its declaration's, which the caller made with what the
/// replacement binds.
///
/// # Errors
///
/// As [`replace_regions`], and a site the replacement could not close.
pub fn replace_generator(
    ctx: &Context,
    generator: GeneratorOp,
    replacement: &impl Replacement,
) -> Result<()> {
    let params = ExportContext::default();
    let op = generator.get_operation();
    let mut replacer = Replacer::new(&params, replacement);
    replacer.region_op(ctx, op)?;
    let results = generator
        .result_types(ctx)
        .into_iter()
        .map(|result| replacer.ty(ctx, result))
        .collect::<Result<Vec<_>>>()?;
    if let Some(refused) = replacer.refused {
        return input_err_noloc!("{refused}");
    }
    let inputs = generator
        .body(ctx)
        .deref(ctx)
        .arguments()
        .map(|argument| argument.get_type(ctx))
        .collect();
    let function_type = FunctionType::get(ctx, inputs, results).into();
    op.deref_mut(ctx)
        .attributes
        .set(ATTR_KEY_FUNCTION_TYPE.clone(), TypeAttr::new(function_type));
    Ok(())
}

/// The replacer over a region's types and attributes, by the policy `R`.
struct Replacer<'r, R> {
    replacement: &'r R,
    params: &'r ExportContext,
    /// Each value type replaced.
    values: HashMap<TypeHandle, TypeHandle>,
    /// Each attribute type replaced.
    types: HashMap<TypeHandle, TypeHandle>,
    /// The first site the policy could not close.
    refused: Option<ParamError>,
}

impl<'r, R: Replacement> Replacer<'r, R> {
    fn new(params: &'r ExportContext, replacement: &'r R) -> Self {
        Self {
            replacement,
            params,
            values: HashMap::new(),
            types: HashMap::new(),
            refused: None,
        }
    }

    /// Replace through every block, op, and value of `op`'s regions.
    fn region_op(&mut self, ctx: &Context, op: Ptr<Operation>) -> Result<()> {
        for block in region_blocks(ctx, op) {
            self.block(ctx, block)?;
        }
        Ok(())
    }

    fn block(&mut self, ctx: &Context, block: Ptr<BasicBlock>) -> Result<()> {
        let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
        for argument in arguments {
            self.value(ctx, argument)?;
        }
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        for op in ops {
            let results: Vec<Value> = op.deref(ctx).results().collect();
            for result in results {
                self.value(ctx, result)?;
            }
            self.attributes(ctx, op)?;
            self.region_op(ctx, op)?;
        }
        Ok(())
    }

    /// Replace `value`'s type, as MIR's register types are.
    fn value(&mut self, ctx: &Context, value: Value) -> Result<()> {
        let handle = value.get_type(ctx);
        let replaced = if let Some(&replaced) = self.values.get(&handle) {
            replaced
        } else {
            let replaced = self.replaced(ctx, handle, R::value_ty)?;
            self.values.insert(handle, replaced);
            replaced
        };
        if replaced != handle {
            value.set_type(ctx, replaced);
        }
        Ok(())
    }

    /// `handle`, an attribute's type, replaced.
    fn ty(&mut self, ctx: &Context, handle: TypeHandle) -> Result<TypeHandle> {
        if let Some(&replaced) = self.types.get(&handle) {
            return Ok(replaced);
        }
        let replaced = self.replaced(ctx, handle, R::ty)?;
        self.types.insert(handle, replaced);
        Ok(replaced)
    }

    /// `handle` replaced by `replace`; itself, the refusal recorded, when
    /// the policy cannot close it.
    fn replaced(
        &mut self,
        ctx: &Context,
        handle: TypeHandle,
        replace: impl FnOnce(&R, &Ty) -> std::result::Result<Ty, ParamError>,
    ) -> Result<TypeHandle> {
        let ty = export_type(ctx, self.params, handle)?;
        Ok(match self.kept(replace(self.replacement, &ty)) {
            Some(replaced) if replaced != ty => import_type(ctx, &replaced)?,
            Some(_) | None => handle,
        })
    }

    /// Record `result`'s refusal, if any.
    fn kept<T>(&mut self, result: std::result::Result<T, ParamError>) -> Option<T> {
        result
            .map_err(|error| {
                self.refused.get_or_insert(error);
            })
            .ok()
    }

    /// Replace each attribute of `op`, by its kind.
    fn attributes(&mut self, ctx: &Context, op: Ptr<Operation>) -> Result<()> {
        let name = Operation::get_opid(op, ctx).to_string();
        let variant_indexed = VARIANT_INDEXED.contains(&name.as_str());
        let field_indexed = Operation::is_op::<StructGepOp>(op, ctx);
        let constants = self.constants(ctx, op, variant_indexed || field_indexed)?;
        let keys: Vec<Identifier> = op.deref(ctx).attributes.0.keys().cloned().collect();
        for key in keys {
            if constants.contains(&key) {
                continue;
            }
            let replaced = {
                let operation = op.deref(ctx);
                let Some(attribute) = operation.attributes.0.get(&key) else {
                    continue;
                };
                let attribute = attribute.clone();
                drop(operation);
                if key == ATTR_KEY_CONDS {
                    self.conditions(ctx, &*attribute)?
                } else if variant_indexed && key == ATTR_KEY_INDEX {
                    self.variant_index(ctx, &*attribute)?
                } else if field_indexed && key == ATTR_KEY_INDEX {
                    self.field_index(ctx, &*attribute)?
                } else {
                    self.attribute(ctx, &name, &key, &*attribute)?
                }
            };
            if let Some(replaced) = replaced {
                op.deref_mut(ctx).attributes.0.insert(key, replaced);
            }
        }
        if let Some(comptime_for) = Operation::get_op::<ComptimeForOp>(op, ctx) {
            comptime_for.retype_binder(ctx)?;
        }
        Ok(())
    }

    /// Replace each constant `op` holds with its form gap, as MIR's
    /// constant visit does; the keys the constants take. A
    /// `kgen.param_constant`'s value is retyped by its replaced result
    /// even when MIR's constant, which its register types, is unchanged,
    /// as upstream's `AttrTypeReplacer` replaces a typed attribute's type
    /// and the op's verifier requires. A variant op's index, or a
    /// `kgen.struct_gep`'s (`indexed`), is no constant but MIR's variant
    /// or field index.
    fn constants(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        indexed: bool,
    ) -> Result<Vec<Identifier>> {
        let mut keys = Vec::new();
        for (value_key, form_key) in constant_keys() {
            if indexed && *value_key == ATTR_KEY_INDEX {
                continue;
            }
            let Some(constant) = constant_of(ctx, op, value_key, form_key) else {
                continue;
            };
            keys.push(value_key.clone());
            keys.push(form_key.clone());
            let k = export_constant(ctx, self.params, &constant)?;
            let mut replaced = k.clone();
            if self
                .kept(self.replacement.constant(&mut replaced))
                .is_none()
            {
                continue;
            }
            let held = constant.value.ty(ctx);
            let ty = if *value_key == ATTR_KEY_VALUE && Operation::is_op::<ParamConstantOp>(op, ctx)
            {
                op.deref(ctx).get_result(0).get_type(ctx)
            } else if replaced == k {
                continue;
            } else {
                self.ty(ctx, held)?
            };
            if replaced == k && ty == held {
                continue;
            }
            let constant = import_constant(ctx, &replaced, ty)?;
            replace_constant(ctx, op, value_key, form_key, constant);
        }
        Ok(keys)
    }

    /// A `comptime if`'s conditions, each a constant MIR's walk visits.
    fn conditions(
        &mut self,
        ctx: &Context,
        attribute: &dyn pliron::attribute::Attribute,
    ) -> Result<Option<pliron::attribute::AttrObj>> {
        let Some(conds) = attribute.downcast_ref::<VecAttr>() else {
            return input_err_noloc!("an `hlcf.comptime_if`'s conditions are a list");
        };
        let mut changed = false;
        let mut replaced = Vec::new();
        for cond in &conds.0 {
            let Some(cond) = cond.downcast_ref::<ParamAttr>() else {
                return input_err_noloc!(
                    "an `hlcf.comptime_if`'s condition is a `kgen.param_expr`"
                );
            };
            let k = export_const(ctx, self.params, cond)?;
            let mut visited = k.clone();
            if self.kept(self.replacement.constant(&mut visited)).is_none() || visited == k {
                replaced.push(cond.clone().into());
                continue;
            }
            changed = true;
            replaced.push(import_const(ctx, &visited)?.into());
        }
        Ok(changed.then(|| Box::new(VecAttr::new(replaced)) as pliron::attribute::AttrObj))
    }

    /// A variant op's index, as MIR's variant index visit replaces it.
    fn variant_index(
        &mut self,
        ctx: &Context,
        attribute: &dyn pliron::attribute::Attribute,
    ) -> Result<Option<pliron::attribute::AttrObj>> {
        let Some(index) = attribute.downcast_ref::<ParamAttr>() else {
            return Ok(None);
        };
        let expr = export_param(ctx, self.params, index)?;
        let mut visited = IndexAttr::Expr(expr.clone());
        if self
            .kept(self.replacement.variant_index(&mut visited))
            .is_none()
        {
            return Ok(None);
        }
        match visited {
            IndexAttr::Expr(replaced) if replaced != expr => {
                Ok(Some(Box::new(import_param(ctx, &replaced)?)))
            }
            IndexAttr::Expr(_) => Ok(None),
            IndexAttr::Known(_) => input_err_noloc!("a variant index replaces to an expression"),
        }
    }

    /// A `kgen.struct_gep`'s index, as MIR's field index visit replaces it
    /// (`IndexAttr::try_map_expr`): known once the replaced expression is
    /// an integer.
    fn field_index(
        &mut self,
        ctx: &Context,
        attribute: &dyn pliron::attribute::Attribute,
    ) -> Result<Option<pliron::attribute::AttrObj>> {
        let Some(index) = attribute.downcast_ref::<ParamAttr>() else {
            return Ok(None);
        };
        let expr = export_param(ctx, self.params, index)?;
        let mut visited = IndexAttr::Expr(expr.clone());
        if self
            .kept(self.replacement.field_index(&mut visited))
            .is_none()
        {
            return Ok(None);
        }
        Ok(match visited {
            IndexAttr::Known(index) => Some(Box::new(index_attr(ctx, index as u64))),
            IndexAttr::Expr(replaced) if replaced != expr => {
                Some(Box::new(import_param(ctx, &replaced)?))
            }
            IndexAttr::Expr(_) => None,
        })
    }

    /// `attribute`, under `key` on the op `name`, replaced by its kind;
    /// `None` when the replacement leaves it.
    fn attribute(
        &mut self,
        ctx: &Context,
        name: &str,
        key: &Identifier,
        attribute: &dyn pliron::attribute::Attribute,
    ) -> Result<Option<pliron::attribute::AttrObj>> {
        if let Some(param) = attribute.downcast_ref::<ParamAttr>() {
            return Ok(self
                .expression(ctx, param)?
                .map(|param| Box::new(param) as _));
        }
        if let Some(ty) = attribute.downcast_ref::<TypeAttr>() {
            let handle = TypedAttrInterface::get_type(ty, ctx);
            let replaced = self.ty(ctx, handle)?;
            return Ok((replaced != handle).then(|| Box::new(TypeAttr::new(replaced)) as _));
        }
        if let Some(list) = attribute.downcast_ref::<VecAttr>() {
            let mut changed = false;
            let mut replaced = Vec::new();
            for element in &list.0 {
                match self.attribute(ctx, name, key, &**element)? {
                    Some(element) => {
                        changed = true;
                        replaced.push(element);
                    }
                    None => replaced.push(element.clone()),
                }
            }
            return Ok(changed.then(|| Box::new(VecAttr::new(replaced)) as _));
        }
        if let Some(decl) = attribute.downcast_ref::<ParamDeclAttr>() {
            let mut binder = decl.reference()?;
            let held = binder.clone();
            if self.kept(self.replacement.binder(&mut binder)).is_none() || binder == held {
                return Ok(None);
            }
            return Ok(Some(Box::new(ParamDeclAttr {
                binder: PayloadBinder::from_ref(&binder),
                ty: decl.ty,
            })));
        }
        if let Some(symbol) = attribute.downcast_ref::<FuncSymbolAttr>() {
            let arguments = self.ty_args(ctx, &symbol.arguments)?;
            return Ok((arguments != symbol.arguments).then(|| {
                Box::new(FuncSymbolAttr {
                    arguments,
                    ..symbol.clone()
                }) as _
            }));
        }
        if let Some(call) = attribute.downcast_ref::<CallAttr>() {
            let replaced = CallAttr {
                receiver: self.optional_ty(ctx, &call.receiver)?,
                spread: call.spread.clone(),
                param_args: self.param_args(ctx, &call.param_args)?,
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(call) = attribute.downcast_ref::<CallIndirectAttr>() {
            let replaced = CallIndirectAttr {
                param_decls: self.param_decls(ctx, call.param_decls)?,
                instantiated_args: self.ty_args(ctx, &call.instantiated_args)?,
                instantiated_contract: self.optional_ty(ctx, &call.instantiated_contract)?,
                param_args: self.param_args(ctx, &call.param_args)?,
                ..call.clone()
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(call) = attribute.downcast_ref::<CallParamAttr>() {
            let replaced = CallParamAttr {
                param_decls: self.param_decls(ctx, call.param_decls)?,
                instantiated_args: self.ty_args(ctx, &call.instantiated_args)?,
                param_args: self.param_args(ctx, &call.param_args)?,
                ..call.clone()
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(call) = attribute.downcast_ref::<MethodCallAttr>() {
            let replaced = MethodCallAttr {
                param_decls: self.param_decls(ctx, call.param_decls)?,
                instantiated_args: self.ty_args(ctx, &call.instantiated_args)?,
                param_args: self.param_args(ctx, &call.param_args)?,
                ..call.clone()
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(witness) = attribute.downcast_ref::<GetWitnessAttr>() {
            let type_value = self.ty(ctx, witness.type_value)?;
            return Ok((type_value != witness.type_value).then(|| {
                Box::new(GetWitnessAttr {
                    type_value,
                    ..witness.clone()
                }) as _
            }));
        }
        if let Some(store) = attribute.downcast_ref::<VarStoreAttr>() {
            let replaced = VarStoreAttr {
                binding_ty: self.optional_ty(ctx, &store.binding_ty)?,
                ..store.clone()
            };
            return Ok((replaced != *store).then(|| Box::new(replaced) as _));
        }
        if let Some(place) = attribute.downcast_ref::<PlaceAttr>() {
            let replaced = PlaceAttr {
                root_ty: self.optional_ty(ctx, &place.root_ty)?,
                ty: self.optional_ty(ctx, &place.ty)?,
                ..place.clone()
            };
            return Ok((replaced != *place).then(|| Box::new(replaced) as _));
        }
        if let Some(generation) = attribute.downcast_ref::<LoansAttr>() {
            let replaced = LoansAttr {
                loans: generation
                    .loans
                    .iter()
                    .map(|loan| {
                        Ok(PayloadLoan {
                            root_ty: self.optional_ty(ctx, &loan.root_ty)?,
                            ty: self.optional_ty(ctx, &loan.ty)?,
                            ..loan.clone()
                        })
                    })
                    .collect::<Result<_>>()?,
                ..generation.clone()
            };
            return Ok((replaced != *generation).then(|| Box::new(replaced) as _));
        }
        if holds_no_part(attribute) || keeps_slot_gap(attribute) {
            return Ok(None);
        }
        input_err_noloc!(
            "the replacer lists no `{}` attribute, as `{name}`'s `{key}` holds",
            attribute.get_attr_id()
        )
    }

    /// The parameter expression `param` replaced.
    fn expression(&mut self, ctx: &Context, param: &ParamAttr) -> Result<Option<ParamAttr>> {
        let expr = export_param(ctx, self.params, param)?;
        let mut visited = Const::Param(expr.clone());
        if self.kept(self.replacement.constant(&mut visited)).is_none() {
            return Ok(None);
        }
        let Const::Param(replaced) = visited else {
            return input_err_noloc!("a parameter expression replaces to an expression");
        };
        if replaced == expr {
            return Ok(None);
        }
        let attr = import_param(ctx, &replaced)?;
        // An expression typed apart from its meta-type keeps its type,
        // instantiated.
        if import_param(ctx, &expr)?.get_type(ctx) != param.get_type(ctx) {
            let ty = self.ty(ctx, param.get_type(ctx))?;
            return Ok(Some(attr.retyped(ctx, ty)));
        }
        Ok(Some(attr))
    }

    fn optional_ty(&mut self, ctx: &Context, ty: &OptionalType) -> Result<OptionalType> {
        Ok(match ty {
            OptionalType::Some(handle) => OptionalType::Some(self.ty(ctx, *handle)?),
            OptionalType::Absent => OptionalType::Absent,
        })
    }

    /// The parameters a call's contract declares, `handle` a
    /// `!kgen.generator` over them, replaced where the policy replaces a
    /// contract ([`Replacement::REPLACES_CONTRACTS`]).
    fn param_decls(&self, ctx: &Context, handle: TypeHandle) -> Result<TypeHandle> {
        if !R::REPLACES_CONTRACTS {
            return Ok(handle);
        }
        let Some(generator) = read::<GeneratorType>(ctx, handle) else {
            return input_err_noloc!("a call's `param_decls` is a `!kgen.generator`");
        };
        let decls = export_generator(ctx, self.params, &generator)?;
        let mut replaced = decls.clone();
        self.replacement.param_decls(&mut replaced);
        if replaced == decls {
            return Ok(handle);
        }
        import_generator(ctx, &replaced, generator.body)
    }

    /// Compile-time arguments, each replaced as MIR's type argument is.
    fn ty_args(&mut self, ctx: &Context, args: &[PayloadTyArg]) -> Result<Vec<PayloadTyArg>> {
        let exported = export_ty_args(ctx, self.params, args)?;
        let mut replaced: Vec<TyArg> = Vec::with_capacity(exported.len());
        for argument in &exported {
            let mut visited = argument.clone();
            if self.kept(self.replacement.ty_arg(&mut visited)).is_none() {
                return Ok(args.to_vec());
            }
            replaced.push(visited);
        }
        if replaced == exported {
            return Ok(args.to_vec());
        }
        import_ty_args(ctx, &replaced)
    }

    /// A call's parameter arguments, each expression replaced as MIR's
    /// parameter argument is.
    fn param_args(
        &mut self,
        ctx: &Context,
        args: &[PayloadParamArg],
    ) -> Result<Vec<PayloadParamArg>> {
        args.iter()
            .map(|argument| {
                let OptionalParam::Some(key) = argument.expr else {
                    return Ok(argument.clone());
                };
                let expr = export_key(ctx, self.params, key)?;
                let mut visited = MirParamArg {
                    name: None,
                    value: None,
                    expr: Some(expr.clone()),
                };
                let replaced = self
                    .kept(self.replacement.param_arg(&mut visited))
                    .and_then(|()| visited.expr.filter(|replaced| *replaced != expr));
                Ok(match replaced {
                    Some(replaced) => PayloadParamArg {
                        expr: OptionalParam::Some(import_key(ctx, &replaced)?),
                        ..argument.clone()
                    },
                    None => argument.clone(),
                })
            })
            .collect()
    }
}

/// Whether `attribute` is one a body keeping its slots holds, beside those
/// [`holds_no_part`] lists, that names no type: a slot's name, a use's mode
/// and constructor, a step's or storage's kind, or an origin's path, whose
/// spelling a replacement leaves.
fn keeps_slot_gap(attribute: &dyn pliron::attribute::Attribute) -> bool {
    attribute.is::<SlotsAttr>()
        || attribute.is::<VarAttr>()
        || attribute.is::<VarUseAttr>()
        || attribute.is::<ProjectAttr>()
        || attribute.is::<TupleMakeAttr>()
        || attribute.is::<IntrinsicAttr>()
        || attribute.is::<InvalidateAttr>()
        || attribute.is::<CapturesAttr>()
}
