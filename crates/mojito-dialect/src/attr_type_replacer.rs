//! The replacement of an op's types and parameters, MLIR's
//! `AttrTypeReplacer`.
//!
//! [`replace_regions`] walks the regions of an op and replaces every value
//! type and every part an attribute holds, by the policy a client gives as
//! a [`Replacement`]: a call's binding of its callee's parameters
//! ([`Instantiation`], which `transforms::instantiation` applies to a
//! cloned generator), or the emitter's move of a closure storage's
//! enclosing binders to its own, applied to each generator it built under
//! the storage ([`replace_generator`]). The walk over the same parts is
//! `attr_type_walker`'s.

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

use crate::attr_type_walker::{VARIANT_INDEXED, constant_keys, holds_no_part};
use crate::hlcf::ops::{ATTR_KEY_CONDS, ComptimeForOp};
use crate::kgen::call::ATTR_KEY_CALLEE;
use crate::kgen::conformance::ATTR_KEY_VALUE;
use crate::kgen::constant::{ParamConstantOp, constant_bool, constant_of, replace_constant};
use crate::kgen::memory::{ATTR_KEY_INDEX, StructGepOp};
use crate::kgen::ops::{ATTR_KEY_FUNCTION_TYPE, FunctionLikeInterface, GeneratorOp};
use crate::kgen::param::callable::FuncSymbolAttr;
use crate::kgen::param::error::ParamError;
use crate::kgen::param::generator::declared_type;
use crate::kgen::param::type_attrs::GetWitnessAttr;
use crate::kgen::param::{ParamDeclAttr, ParamKey, PayloadBinder};
use crate::kgen::pog::OptionalType;
use crate::kgen::types::GeneratorType;
use crate::lit::application::known_count;
use crate::mojito::call::{
    CallAttr, CallIndirectAttr, CallParamAttr, MethodCallAttr, OptionalParam, PayloadParamArg,
};
use crate::mojito::loan::{LoansAttr, PayloadLoan};
use crate::mojito::slot::{PlaceAttr, VarStoreAttr};
use crate::op_attributes::set_op_attr;
use crate::pop::memory::index_attr;
use crate::rewriter::region_blocks;
use crate::types::{PayloadTyArg, dyn_cast};

/// What a replacement makes of each kind of part, an error where it cannot
/// close one. A part it leaves is the same handle.
pub trait Replacement {
    /// The type of a value, an op's result or a block's argument.
    fn value_ty(
        &self,
        ctx: &Context,
        ty: TypeHandle,
    ) -> std::result::Result<TypeHandle, ParamError> {
        self.ty(ctx, ty)
    }

    /// A type an attribute holds.
    fn ty(&self, ctx: &Context, ty: TypeHandle) -> std::result::Result<TypeHandle, ParamError>;

    /// A parameter expression.
    fn param(&self, ctx: &Context, key: ParamKey) -> std::result::Result<ParamKey, ParamError>;

    /// A variant op's index, an expression.
    fn variant_index(
        &self,
        ctx: &Context,
        index: ParamKey,
    ) -> std::result::Result<ParamKey, ParamError> {
        self.param(ctx, index)
    }

    /// The binder a `comptime for` declares; `None` for one it leaves.
    fn binder(&self, ctx: &Context, binder: &PayloadBinder) -> Option<PayloadBinder>;

    fn ty_arg(
        &self,
        ctx: &Context,
        argument: &PayloadTyArg,
    ) -> std::result::Result<PayloadTyArg, ParamError>;

    /// The function `callee` an op names, whole; `None` for a replacement that
    /// leaves its symbol and its signature, whose arguments are then replaced.
    ///
    /// # Errors
    ///
    /// A site the replacement leaves open, by its contextual message.
    fn callee(
        &self,
        _: &Context,
        _: &FuncSymbolAttr,
    ) -> std::result::Result<Option<FuncSymbolAttr>, ParamError> {
        Ok(None)
    }

    /// The parameters a call's contract declares; `None` for a replacement
    /// that leaves a contract its callee's own.
    fn contract(&self, _: &Context, _: &GeneratorType) -> Option<GeneratorType> {
        None
    }
}

/// Replace every value type and attribute part of `op`'s regions by
/// `replacement`; the first site it could not close, which keeps its
/// spelling, or `None`.
///
/// # Errors
///
/// An attribute of a kind the replacer does not list.
pub fn replace_regions(
    ctx: &Context,
    op: Ptr<Operation>,
    replacement: &impl Replacement,
) -> Result<Option<ParamError>> {
    let mut replacer = Replacer::new(replacement);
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
    let op = generator.get_operation();
    let mut replacer = Replacer::new(replacement);
    replacer.region_op(ctx, op)?;
    let results = generator
        .result_types(ctx)
        .into_iter()
        .map(|result| replacer.ty(ctx, result))
        .collect();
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
    set_op_attr(
        ctx,
        op,
        &ATTR_KEY_FUNCTION_TYPE,
        TypeAttr::new(function_type),
    );
    Ok(())
}

/// The replacer over a region's types and attributes, by the policy `R`.
struct Replacer<'r, R> {
    replacement: &'r R,
    /// Each value type replaced.
    values: HashMap<TypeHandle, TypeHandle>,
    /// Each attribute type replaced.
    types: HashMap<TypeHandle, TypeHandle>,
    /// The first site the policy could not close.
    refused: Option<ParamError>,
}

impl<'r, R: Replacement> Replacer<'r, R> {
    fn new(replacement: &'r R) -> Self {
        Self {
            replacement,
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
            self.value(ctx, argument);
        }
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        for op in ops {
            let results: Vec<Value> = op.deref(ctx).results().collect();
            for result in results {
                self.value(ctx, result);
            }
            self.attributes(ctx, op)?;
            self.region_op(ctx, op)?;
        }
        Ok(())
    }

    /// Replace `value`'s type; one the policy cannot close is kept.
    fn value(&mut self, ctx: &Context, value: Value) {
        let handle = value.get_type(ctx);
        let replaced = if let Some(&replaced) = self.values.get(&handle) {
            replaced
        } else {
            let replaced = self.replacement.value_ty(ctx, handle);
            let replaced = self.kept(replaced).unwrap_or(handle);
            self.values.insert(handle, replaced);
            replaced
        };
        if replaced != handle {
            value.set_type(ctx, replaced);
        }
    }

    /// `handle`, an attribute's type, replaced; itself when the policy cannot
    /// close it.
    fn ty(&mut self, ctx: &Context, handle: TypeHandle) -> TypeHandle {
        if let Some(&replaced) = self.types.get(&handle) {
            return replaced;
        }
        let replaced = self.replacement.ty(ctx, handle);
        let replaced = self.kept(replaced).unwrap_or(handle);
        self.types.insert(handle, replaced);
        replaced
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
        let constants = self.constants(ctx, op, variant_indexed || field_indexed);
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
                    self.field_index(ctx, &*attribute)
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

    /// Replace each constant `op` holds with its form gap; the keys the
    /// constants take. A `kgen.param_constant`'s value is retyped by its
    /// replaced result even when the constant is otherwise unchanged, as
    /// upstream's `AttrTypeReplacer` replaces a typed attribute's type and the
    /// op's verifier requires. A variant op's index, or a `kgen.struct_gep`'s
    /// (`indexed`), is no constant but a variant or field index.
    fn constants(&mut self, ctx: &Context, op: Ptr<Operation>, indexed: bool) -> Vec<Identifier> {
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
            let replaced = constant.replaced(ctx, self.replacement);
            let Some(replaced) = self.kept(replaced) else {
                continue;
            };
            let held = constant.value.ty(ctx);
            let ty = if *value_key == ATTR_KEY_VALUE && Operation::is_op::<ParamConstantOp>(op, ctx)
            {
                op.deref(ctx).get_result(0).get_type(ctx)
            } else if replaced == constant {
                continue;
            } else {
                self.ty(ctx, held)
            };
            if replaced == constant && ty == held {
                continue;
            }
            let constant = replaced.retyped(ctx, ty);
            replace_constant(ctx, op, value_key, form_key, constant);
        }
        keys
    }

    /// A `comptime if`'s conditions, each a constant.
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
            let Some(cond) = ParamKey::of(ctx, &**cond) else {
                return input_err_noloc!(
                    "an `hlcf.comptime_if`'s condition is a parameter expression"
                );
            };
            let visited = constant_bool(ctx, cond)
                .is_none()
                .then(|| self.expression(ctx, cond))
                .flatten();
            changed |= visited.is_some();
            replaced.push(visited.unwrap_or(cond).attribute(ctx));
        }
        Ok(changed.then(|| Box::new(VecAttr::new(replaced)) as pliron::attribute::AttrObj))
    }

    /// A variant op's index.
    fn variant_index(
        &mut self,
        ctx: &Context,
        attribute: &dyn pliron::attribute::Attribute,
    ) -> Result<Option<pliron::attribute::AttrObj>> {
        let Some(index) = ParamKey::of(ctx, attribute) else {
            return Ok(None);
        };
        let replaced = self.replacement.variant_index(ctx, index);
        let Some(replaced) = self.kept(replaced).filter(|replaced| *replaced != index) else {
            return Ok(None);
        };
        if known_index(ctx, replaced).is_some() {
            return input_err_noloc!("a variant index replaces to an expression");
        }
        Ok(Some(replaced.attribute(ctx)))
    }

    /// A `kgen.struct_gep`'s index: known once the replaced expression is an
    /// integer.
    fn field_index(
        &mut self,
        ctx: &Context,
        attribute: &dyn pliron::attribute::Attribute,
    ) -> Option<pliron::attribute::AttrObj> {
        let index = ParamKey::of(ctx, attribute)?;
        let replaced = self.replacement.param(ctx, index);
        let replaced = self.kept(replaced)?;
        match known_index(ctx, replaced) {
            Some(known) => Some(Box::new(index_attr(ctx, known))),
            None => (replaced != index).then(|| replaced.attribute(ctx)),
        }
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
        if *key == ATTR_KEY_CALLEE
            && let Some(witness) = attribute.downcast_ref::<GetWitnessAttr>()
        {
            // The requirement called is resolved by its call, not evaluated.
            let subject = witness.subject(ctx);
            let replaced = self.ty(ctx, subject);
            return Ok(
                (replaced != subject).then(|| Box::new(witness.of_subject(ctx, replaced)) as _)
            );
        }
        // A function an op names keeps its symbol and its declared signature,
        // unless the replacement names another.
        if let Some(symbol) = attribute.downcast_ref::<FuncSymbolAttr>() {
            let replaced = self.replacement.callee(ctx, symbol);
            if let Some(replaced) = self.kept(replaced).flatten() {
                return Ok((replaced != *symbol).then(|| Box::new(replaced) as _));
            }
            let arguments = self.ty_args(ctx, &symbol.arguments);
            return Ok((arguments != symbol.arguments).then(|| {
                Box::new(FuncSymbolAttr {
                    arguments,
                    ..symbol.clone()
                }) as _
            }));
        }
        if let Some(param) = ParamKey::of(ctx, attribute) {
            return Ok(self
                .expression(ctx, param)
                .map(|param| param.attribute(ctx)));
        }
        if let Some(ty) = attribute.downcast_ref::<TypeAttr>() {
            let handle = TypedAttrInterface::get_type(ty, ctx);
            let replaced = self.ty(ctx, handle);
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
            let binder = self.replacement.binder(ctx, &decl.binder);
            return Ok(binder
                .filter(|binder| *binder != decl.binder)
                .map(|binder| {
                    Box::new(ParamDeclAttr {
                        binder,
                        ty: decl.ty,
                    }) as _
                }));
        }
        if let Some(call) = attribute.downcast_ref::<CallAttr>() {
            let replaced = CallAttr {
                receiver: self.optional_ty(ctx, &call.receiver),
                spread: call.spread.clone(),
                param_args: self.param_args(ctx, &call.param_args),
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(call) = attribute.downcast_ref::<CallIndirectAttr>() {
            let replaced = CallIndirectAttr {
                param_decls: self.param_decls(ctx, call.param_decls)?,
                instantiated_args: self.ty_args(ctx, &call.instantiated_args),
                instantiated_contract: self.optional_ty(ctx, &call.instantiated_contract),
                param_args: self.param_args(ctx, &call.param_args),
                ..call.clone()
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(call) = attribute.downcast_ref::<CallParamAttr>() {
            let replaced = CallParamAttr {
                param_decls: self.param_decls(ctx, call.param_decls)?,
                instantiated_args: self.ty_args(ctx, &call.instantiated_args),
                param_args: self.param_args(ctx, &call.param_args),
                ..call.clone()
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(call) = attribute.downcast_ref::<MethodCallAttr>() {
            let replaced = MethodCallAttr {
                param_decls: self.param_decls(ctx, call.param_decls)?,
                instantiated_args: self.ty_args(ctx, &call.instantiated_args),
                param_args: self.param_args(ctx, &call.param_args),
                ..call.clone()
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(store) = attribute.downcast_ref::<VarStoreAttr>() {
            let replaced = VarStoreAttr {
                binding_ty: self.optional_ty(ctx, &store.binding_ty),
                ..store.clone()
            };
            return Ok((replaced != *store).then(|| Box::new(replaced) as _));
        }
        if let Some(place) = attribute.downcast_ref::<PlaceAttr>() {
            let replaced = PlaceAttr {
                root_ty: self.optional_ty(ctx, &place.root_ty),
                ty: self.optional_ty(ctx, &place.ty),
                ..place.clone()
            };
            return Ok((replaced != *place).then(|| Box::new(replaced) as _));
        }
        if let Some(generation) = attribute.downcast_ref::<LoansAttr>() {
            let replaced = LoansAttr {
                loans: generation
                    .loans
                    .iter()
                    .map(|loan| PayloadLoan {
                        root_ty: self.optional_ty(ctx, &loan.root_ty),
                        ty: self.optional_ty(ctx, &loan.ty),
                        ..loan.clone()
                    })
                    .collect(),
            };
            return Ok((replaced != *generation).then(|| Box::new(replaced) as _));
        }
        if holds_no_part(attribute) {
            return Ok(None);
        }
        input_err_noloc!(
            "the replacer lists no `{}` attribute, as `{name}`'s `{key}` holds",
            attribute.get_attr_id()
        )
    }

    /// The parameter expression `param` replaced; `None` for one the policy
    /// leaves or cannot close.
    fn expression(&mut self, ctx: &Context, param: ParamKey) -> Option<ParamKey> {
        let replaced = self.replacement.param(ctx, param);
        self.kept(replaced).filter(|replaced| *replaced != param)
    }

    fn optional_ty(&mut self, ctx: &Context, ty: &OptionalType) -> OptionalType {
        match ty {
            OptionalType::Some(handle) => OptionalType::Some(self.ty(ctx, *handle)),
            OptionalType::Absent => OptionalType::Absent,
        }
    }

    /// The parameters a call's contract declares, `handle` a
    /// `!kgen.generator` over them ([`Replacement::contract`]).
    fn param_decls(&self, ctx: &Context, handle: TypeHandle) -> Result<TypeHandle> {
        let Some(generator) = dyn_cast::<GeneratorType>(ctx, handle) else {
            return input_err_noloc!("a call's `param_decls` is a `!kgen.generator`");
        };
        Ok(self
            .replacement
            .contract(ctx, &generator)
            .filter(|replaced| *replaced != *generator)
            .map_or(handle, |replaced| declared_type(ctx, replaced)))
    }

    /// Compile-time arguments, each replaced; one the policy cannot close
    /// keeps them all.
    fn ty_args(&mut self, ctx: &Context, args: &[PayloadTyArg]) -> Vec<PayloadTyArg> {
        let replaced = args
            .iter()
            .map(|argument| self.replacement.ty_arg(ctx, argument))
            .collect();
        self.kept(replaced).unwrap_or_else(|| args.to_vec())
    }

    /// A call's parameter arguments, each expression replaced.
    fn param_args(&mut self, ctx: &Context, args: &[PayloadParamArg]) -> Vec<PayloadParamArg> {
        args.iter()
            .map(|argument| {
                let OptionalParam::Some(key) = argument.expr else {
                    return argument.clone();
                };
                self.expression(ctx, key).map_or_else(
                    || argument.clone(),
                    |replaced| PayloadParamArg {
                        expr: OptionalParam::Some(replaced),
                        ..argument.clone()
                    },
                )
            })
            .collect()
    }
}

/// The element the closed `index` names.
fn known_index(ctx: &Context, index: ParamKey) -> Option<u64> {
    u64::try_from(known_count(ctx, index)?).ok()
}
