//! A generator's instance at a call binding its compile-time parameters.
//!
//! Upstream's `inlineGeneratorCall` builds one before `inlineRegion`
//! splices it: the generator's region cloned, and the call's parameter
//! application replaced through every value type and attribute of the
//! clone, as MLIR's `AttrTypeReplacer` replaces them.
//!
//! The policy at each site is MIR's `Instantiation`
//! (`mojito_mir::mir::instantiation`), which binds the call's arguments,
//! one over the caller's binders kept symbolic:
//!
//! - **a value type**, each op result and block argument, is settled
//!   (`settle_symbolic_cast_pointers`) and instantiated, as MIR's register
//!   types are;
//! - **a type attribute**, a call's receiver, and a witness's type are
//!   instantiated;
//! - **a parameter expression** is replaced: a constant with its form gap
//!   as MIR's constant is, a `kgen.param_constant`'s value retyped by its
//!   replaced result, a variant op's index as MIR's variant index (an
//!   index into a bound pack keeps the call), a `comptime for`'s binder as
//!   MIR's parameter reference;
//! - **a function symbol's and a call's compile-time arguments** are
//!   replaced as MIR's type arguments and parameter arguments are;
//! - a contract's own declarations, a callee's signature, a selecting
//!   bound, and every attribute holding no type or parameter are left, as
//!   MIR's walk leaves them. An attribute of any other kind fails the
//!   instance by name.
//!
//! The binding's reads then run over the instance's ops in MIR's
//! `instantiated` order, each the shared rule, as upstream's substitution
//! folds what it closes:
//!
//! 1. a selecting bound recorded, before the replacement;
//! 2. each initializer witness call the binding closes made its type's
//!    construction ([`construct_initializers`], MIR's
//!    `construct_type_parameters`);
//! 3. each destroy through `Deinitable`'s witness at a closed type given
//!    the index constant MIR's `fold_destroy_witnesses` mints
//!    ([`fold_destroy_witness`]): the call itself stands for MIR's
//!    unnamed destroy, which the splice's lifecycle naming lowers;
//! 4. the closed parameter constants folded and a decided `comptime if`'s
//!    dead arm purged;
//! 5. each witness lookup the binding closes folded, its op made again
//!    from MIR's rule ([`fold_witness_at`]): a witness call through a
//!    bound becomes the member's method call, an operator its dunder
//!    call, a call on an inflated function type its callee's call;
//! 6. the bounds the substituted receivers spell forgotten and a generic
//!    callee's binders adopted.
//!
//! Steps 2 and 3 name what they make after the registers MIR counts past
//! the generator's, constructions first, and the instance's count grows
//! by them ([`Instanced::Bound`]).

use std::collections::HashMap;

use pliron::basic_block::BasicBlock;
use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::builtin::attributes::{
    BoolAttr, GivenNamesAttr, IdentifierAttr, IntegerAttr, StringAttr, TypeAttr, UnitAttr, VecAttr,
};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err_noloc;
use pliron::irbuild::cloning::{IrMapping, clone_operation};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_mir::mir::instantiation::{
    Instantiation, adopt_callee_binders_of, closed_comptime_condition, fold_closed_value,
    fold_witness_at, forget_spelled_bound, parameter_constant, record_selecting_bound,
};
use mojito_mir::mir::visit::{MutTypeVisitor, ParamArgSite, TySite};
use mojito_mir::mir::{
    Const, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr, MirOp, MirParamArg,
};
use mojito_types::param_expr::ParamError;
use mojito_types::types::{IndexAttr, Ty, TyArg, is_symbolic, settle_symbolic_cast_pointers};

use crate::export::{export_body, export_instruction, mir_ordered_ops, value_register};
use crate::fold::FoldAdaptor;
use crate::hlcf::ops::{ATTR_KEY_CONDS, ComptimeIfOp, UnreachableOp, new_op};
use crate::import::{import_instructions, repick_pointer_conversion};
use crate::index::CmpPredicateAttr;
use crate::kgen::call::{CallParamOp, FuncSymbolAttr, GetWitnessAttr};
use crate::kgen::comptime::{ATTR_KEY_MESSAGE, ATTR_KEY_MOJITO_MESSAGE_FORM};
use crate::kgen::conformance::ATTR_KEY_VALUE;
use crate::kgen::constant::{
    ATTR_KEY_INLINE_COUNT, Constant, ParamConstantOp, constant_of, export_const, export_constant,
    import_const, import_constant, replace_constant,
};
use crate::kgen::func::import_generator;
use crate::kgen::memory::{ATTR_KEY_INDEX, StructGepOp};
use crate::kgen::param::{
    ParamAttr, ParamDeclAttr, PayloadBinder, export_key, export_param, import_key, import_param,
};
use crate::kgen::pog::OptionalType;
use crate::kgen::types::NoneType;
use crate::lit::structs::TypeConventionAttr;
use crate::mojito::aggregate::ATTR_KEY_MOJITO_INDEX_FORM;
use crate::mojito::call::{
    CallAttr, CallIndirectAttr, CallMethodOp, CallParamAttr, MethodCallAttr, OptionalBound,
    OptionalParam, PayloadParamArg, import_param_args,
};
use crate::mojito::constant::{
    ATTR_KEY_MOJITO_CONST_FORM, ATTR_KEY_MOJITO_INLINE_COUNT_FORM, ConstFormAttr, SourceSitesAttr,
};
use crate::mojito::foreign::{
    ATTR_KEY_MOJITO_FAILURE_ORDERING_FORM, ATTR_KEY_MOJITO_HAS_SIDE_EFFECTS_FORM,
    ATTR_KEY_MOJITO_INTRIN_FORM, ATTR_KEY_MOJITO_ORDERING_FORM, ATTR_KEY_MOJITO_SYNCSCOPE_FORM,
};
use crate::mojito::memory::PointerConvertOp;
use crate::mojito::scalar::{ATTR_KEY_MOJITO_FASTMATH_FORM, OperatorCallAttr, OperatorCallOp};
use crate::mojito::{BodyAttr, SpanAttr, TryErrorSlotsAttr, UniquedLocAttr};
use crate::pop::atomic::{
    ATTR_KEY_FAILURE_ORDERING, ATTR_KEY_ORDERING, ATTR_KEY_SUCCESS_ORDERING, ATTR_KEY_SYNCSCOPE,
    AtomicBinOpAttr, AtomicOrderingAttr,
};
use crate::pop::call::{ATTR_KEY_HAS_SIDE_EFFECTS, ATTR_KEY_INTRIN};
use crate::pop::memory::index_attr;
use crate::pop::scalar::{ATTR_KEY_FASTMATH, CmpPredAttr};
use crate::rewriter::{PatternRewriter, nested_ops, region_blocks};
use crate::transforms::callees::Callees;
use crate::transforms::initializers::construct_initializers;
use crate::transforms::lifecycle_calls::{destroy_witness, fold_destroy_witness};
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::{
    ExportContext, PayloadTyArg, export_ty_args, export_type, import_ty_args, import_type,
};

/// What [`instance`] made of a generator at a call.
pub enum Instanced {
    /// The instance, a detached clone of the generator the caller erases
    /// once spliced, beside its declaration, the clone's mapping of the
    /// generator's values to the instance's, and MIR's count of its
    /// registers, past those its folds name.
    Bound {
        op: Ptr<Operation>,
        declaration: Box<MirFunctionDeclaration>,
        mapping: IrMapping,
        registers: u32,
    },
    /// The binding keeps the call, as MIR's `instantiated` keeps it: a
    /// site the substitution cannot close, or a closed type no
    /// construction builds.
    Kept,
}

/// The instance of the generator `callee` at `instantiation`, as MIR's
/// `instantiated` builds it ([the module docs](self)).
///
/// MIR counts `registers` registers of `callee`, which is declared
/// `declaration`, and the binding is of a call made in `caller`.
///
/// # Errors
///
/// A type, expression, or body that does not export or import, and an
/// attribute of a kind the replacer does not list.
pub fn instance(
    ctx: &mut Context,
    (callee, registers): (Ptr<Operation>, u32),
    (instantiation, declaration): (&mut Instantiation<'_>, &MirFunctionDeclaration),
    (declarations, caller): (&MirDeclarations, &str),
) -> Result<Instanced> {
    let Some(instance_declaration) = instantiation.declaration(declaration) else {
        return Ok(Instanced::Kept);
    };
    let mut mapping = IrMapping::new();
    let op = clone_operation(
        callee,
        ctx,
        &mut IRRewriter::<DummyListener>::default(),
        &mut mapping,
    );
    match bind(ctx, (op, registers), instantiation, (declarations, caller)) {
        Ok(Some(registers)) => Ok(Instanced::Bound {
            op,
            declaration: Box::new(instance_declaration),
            mapping,
            registers,
        }),
        Ok(None) => {
            Operation::erase(op, ctx);
            Ok(Instanced::Kept)
        }
        Err(error) => {
            Operation::erase(op, ctx);
            Err(error)
        }
    }
}

/// Make `op`, an op of `caller`, again as `instruction`, the instruction
/// MIR's rule rewrote it to, reading its operands, the registers typed as
/// `folded` types them: the op made stands at `op`'s location and call
/// site, its results replace `op`'s, and `op` is erased.
///
/// # Errors
///
/// An instruction that does not import as one op defining `op`'s results.
pub(crate) fn remake(
    ctx: &mut Context,
    (op, caller): (Ptr<Operation>, &str),
    instruction: MirInstr,
    (folded, declarations): (&MirFunction, &MirDeclarations),
) -> Result<()> {
    let operands = op
        .deref(ctx)
        .operands()
        .map(|value| Ok((value_register(ctx, value)?, value)))
        .collect::<Result<HashMap<u32, Value>>>()?;
    let mut fragment = MirFunction {
        reg_types: folded.reg_types.clone(),
        ..MirFunction::default()
    };
    fragment.body.instrs = vec![MirOp::new(instruction, None)];
    let imported = import_instructions(ctx, declarations, (caller, &fragment), op, &operands)?;
    let [made] = imported.ops[..] else {
        return input_err_noloc!("a remade op is made of several ops");
    };
    let location = op.deref(ctx).loc().clone();
    made.deref_mut(ctx).set_loc(location);
    SourceSitesAttr::pass_call_site(ctx, op, made);
    let (old, new): (Vec<Value>, Vec<Value>) = {
        let (old, new) = (op.deref(ctx), made.deref(ctx));
        (old.results().collect(), new.results().collect())
    };
    if old.len() != new.len() {
        return input_err_noloc!("a remade op defines other results than the op it remakes");
    }
    for (old, new) in old.into_iter().zip(new) {
        old.replace_all_uses_with(ctx, &new);
    }
    Operation::erase(op, ctx);
    Ok(())
}

/// Bind the clone `op`, whose registers MIR counts `registers`, in MIR's
/// `instantiated` order; the count past the registers its folds name, or
/// `None` when the binding keeps the call.
fn bind(
    ctx: &mut Context,
    (op, registers): (Ptr<Operation>, u32),
    instantiation: &mut Instantiation<'_>,
    (declarations, caller): (&MirDeclarations, &str),
) -> Result<Option<u32>> {
    let params = ExportContext::default();
    let (_, template, _) = export_body(ctx, &params, op)?;
    rewrite_instructions(ctx, (op, caller), &params, |instruction| {
        record_selecting_bound(instruction, &template.reg_types, declarations)
    })?;
    let mut replacer = Replacer {
        instantiation,
        params: &params,
        values: HashMap::new(),
        types: HashMap::new(),
        refused: None,
    };
    replacer.region_op(ctx, op)?;
    if replacer.refused.is_some() {
        return Ok(None);
    }
    // A conversion whose types closed to a reference and its own pointer
    // is the op the import picks for them.
    let conversions: Vec<Ptr<Operation>> = nested_ops(ctx, op)
        .into_iter()
        .filter(|inner| Operation::is_op::<PointerConvertOp>(*inner, ctx))
        .collect();
    for conversion in conversions {
        repick_pointer_conversion(ctx, conversion);
    }
    let instantiation = replacer.instantiation;
    let mut next = registers;
    if !construct_initializers(
        ctx,
        (caller, op),
        &params,
        (&*instantiation, declarations),
        &mut next,
    )? {
        return Ok(None);
    }
    fold_destroy_witnesses(ctx, op, &params, &mut next)?;
    let (_, replaced, _) = export_body(ctx, &params, op)?;
    fold_parameter_constants(ctx, (op, caller), &params, &replaced)?;
    let (_, folded, _) = export_body(ctx, &params, op)?;
    fold_witnesses(ctx, (op, caller), &params, (&folded, declarations))?;
    let reg_types = folded.reg_types;
    rewrite_instructions(ctx, (op, caller), &params, |instruction| {
        let forgotten = forget_spelled_bound(instruction, &reg_types, declarations);
        adopt_callee_binders_of(instruction, &reg_types) || forgotten
    })?;
    Ok(Some(next))
}

/// The replacer of a binding through a clone's types and attributes,
/// upstream's `AttrTypeReplacer` at MIR's per-site policy.
struct Replacer<'r, 'd> {
    instantiation: &'r mut Instantiation<'d>,
    params: &'r ExportContext,
    /// Each value type replaced: settled, then instantiated.
    values: HashMap<TypeHandle, TypeHandle>,
    /// Each attribute type replaced: instantiated.
    types: HashMap<TypeHandle, TypeHandle>,
    /// The first site the substitution could not close, which keeps the
    /// call.
    refused: Option<ParamError>,
}

impl Replacer<'_, '_> {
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

    /// Settle and instantiate `value`'s type, as MIR's register types are.
    fn value(&mut self, ctx: &Context, value: Value) -> Result<()> {
        let handle = value.get_type(ctx);
        let replaced = if let Some(&replaced) = self.values.get(&handle) {
            replaced
        } else {
            let replaced = self.settled(ctx, value, handle)?;
            self.values.insert(handle, replaced);
            replaced
        };
        if replaced != handle {
            value.set_type(ctx, replaced);
        }
        Ok(())
    }

    /// `handle`, the type of `value`, settled and instantiated.
    fn settled(&mut self, ctx: &Context, value: Value, handle: TypeHandle) -> Result<TypeHandle> {
        let ty = export_type(ctx, self.params, handle)?;
        let settled = settle_symbolic_cast_pointers(&ty);
        let site = TySite::Register(value_register(ctx, value).unwrap_or_default());
        Ok(match self.instantiate(&settled, site) {
            Some(replaced) if replaced == ty => handle,
            Some(replaced) => import_type(ctx, &replaced)?,
            None => handle,
        })
    }

    /// `handle`, an attribute's type, instantiated.
    fn ty(&mut self, ctx: &Context, handle: TypeHandle, site: TySite) -> Result<TypeHandle> {
        if let Some(&replaced) = self.types.get(&handle) {
            return Ok(replaced);
        }
        let ty = export_type(ctx, self.params, handle)?;
        let replaced = match self.instantiate(&ty, site) {
            Some(replaced) if replaced == ty => handle,
            Some(replaced) => import_type(ctx, &replaced)?,
            None => handle,
        };
        self.types.insert(handle, replaced);
        Ok(replaced)
    }

    /// `ty` instantiated at `site`; `None`, the refusal recorded, when the
    /// substitution cannot close it.
    fn instantiate(&mut self, ty: &Ty, site: TySite) -> Option<Ty> {
        let mut ty = ty.clone();
        {
            let visited_result = self.instantiation.visit_ty(&mut ty, site);
            self.kept(visited_result)
        }
        .map(|()| ty)
    }

    /// Record `result`'s refusal, if any.
    fn kept(&mut self, result: std::result::Result<(), ParamError>) -> Option<()> {
        match result {
            Ok(()) => Some(()),
            Err(error) => {
                self.refused.get_or_insert(error);
                None
            }
        }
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
            if {
                let visited_result = self.instantiation.visit_constant(&mut replaced);
                self.kept(visited_result)
            }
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
                self.ty(ctx, held, TySite::Instruction)?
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
            if {
                let visited_result = self.instantiation.visit_constant(&mut visited);
                self.kept(visited_result)
            }
            .is_none()
                || visited == k
            {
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
        if {
            let visited_result = self.instantiation.visit_variant_index(&mut visited);
            self.kept(visited_result)
        }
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
        if {
            let visited_result = self.instantiation.visit_field_index(&mut visited);
            self.kept(visited_result)
        }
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
            let replaced = self.ty(ctx, handle, TySite::Instruction)?;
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
            if {
                let visited_result = self.instantiation.visit_param_ref(&mut binder);
                self.kept(visited_result)
            }
            .is_none()
                || binder == held
            {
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
                receiver: self.optional_ty(ctx, &call.receiver, TySite::Receiver)?,
                spread: call.spread.clone(),
                param_args: self.param_args(ctx, &call.param_args)?,
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(call) = attribute.downcast_ref::<CallIndirectAttr>() {
            let replaced = CallIndirectAttr {
                instantiated_args: self.ty_args(ctx, &call.instantiated_args)?,
                instantiated_contract: self.optional_ty(
                    ctx,
                    &call.instantiated_contract,
                    TySite::Contract,
                )?,
                param_args: self.param_args(ctx, &call.param_args)?,
                ..call.clone()
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(call) = attribute.downcast_ref::<CallParamAttr>() {
            let replaced = CallParamAttr {
                instantiated_args: self.ty_args(ctx, &call.instantiated_args)?,
                param_args: self.param_args(ctx, &call.param_args)?,
                ..call.clone()
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(call) = attribute.downcast_ref::<MethodCallAttr>() {
            let replaced = MethodCallAttr {
                instantiated_args: self.ty_args(ctx, &call.instantiated_args)?,
                param_args: self.param_args(ctx, &call.param_args)?,
                ..call.clone()
            };
            return Ok((replaced != *call).then(|| Box::new(replaced) as _));
        }
        if let Some(witness) = attribute.downcast_ref::<GetWitnessAttr>() {
            let type_value = self.ty(ctx, witness.type_value, TySite::Witness)?;
            return Ok((type_value != witness.type_value).then(|| {
                Box::new(GetWitnessAttr {
                    type_value,
                    ..witness.clone()
                }) as _
            }));
        }
        if left(attribute) {
            return Ok(None);
        }
        input_err_noloc!(
            "the instance's replacer lists no `{}` attribute, as `{name}`'s `{key}` holds",
            attribute.get_attr_id()
        )
    }

    /// The parameter expression `param` replaced.
    fn expression(&mut self, ctx: &Context, param: &ParamAttr) -> Result<Option<ParamAttr>> {
        let expr = export_param(ctx, self.params, param)?;
        let mut visited = Const::Param(expr.clone());
        if {
            let visited_result = self.instantiation.visit_constant(&mut visited);
            self.kept(visited_result)
        }
        .is_none()
        {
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
            let ty = self.ty(ctx, param.get_type(ctx), TySite::Instruction)?;
            return Ok(Some(attr.retyped(ctx, ty)));
        }
        Ok(Some(attr))
    }

    fn optional_ty(
        &mut self,
        ctx: &Context,
        ty: &OptionalType,
        site: TySite,
    ) -> Result<OptionalType> {
        Ok(match ty {
            OptionalType::Some(handle) => OptionalType::Some(self.ty(ctx, *handle, site)?),
            OptionalType::Absent => OptionalType::Absent,
        })
    }

    /// Compile-time arguments, each replaced as MIR's type argument is.
    fn ty_args(&mut self, ctx: &Context, args: &[PayloadTyArg]) -> Result<Vec<PayloadTyArg>> {
        let exported = export_ty_args(ctx, self.params, args)?;
        let mut replaced: Vec<TyArg> = Vec::with_capacity(exported.len());
        for argument in &exported {
            let mut visited = argument.clone();
            if {
                let visited_result = self.instantiation.visit_ty_arg(&mut visited);
                self.kept(visited_result)
            }
            .is_none()
            {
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
                let visited_result = self
                    .instantiation
                    .visit_param_arg(&mut visited, ParamArgSite::Call);
                let replaced = self
                    .kept(visited_result)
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

/// The ops whose `index` is a variant's, upstream's `pop.variant` family.
const VARIANT_INDEXED: [&str; 6] = [
    "kgen.variant_create",
    "kgen.variant_is",
    "kgen.variant_get",
    "mojito.variant_take",
    "mojito.variant_copy",
    "pop.variant_bitcast",
];

/// Each attribute key holding a constant, beside its form gap's.
fn constant_keys() -> [(&'static Identifier, &'static Identifier); 11] {
    [
        (&ATTR_KEY_VALUE, &ATTR_KEY_MOJITO_CONST_FORM),
        (&ATTR_KEY_INDEX, &ATTR_KEY_MOJITO_INDEX_FORM),
        (&ATTR_KEY_INLINE_COUNT, &ATTR_KEY_MOJITO_INLINE_COUNT_FORM),
        (&ATTR_KEY_MESSAGE, &ATTR_KEY_MOJITO_MESSAGE_FORM),
        (&ATTR_KEY_INTRIN, &ATTR_KEY_MOJITO_INTRIN_FORM),
        (
            &ATTR_KEY_HAS_SIDE_EFFECTS,
            &ATTR_KEY_MOJITO_HAS_SIDE_EFFECTS_FORM,
        ),
        (&ATTR_KEY_FASTMATH, &ATTR_KEY_MOJITO_FASTMATH_FORM),
        (&ATTR_KEY_ORDERING, &ATTR_KEY_MOJITO_ORDERING_FORM),
        (&ATTR_KEY_SUCCESS_ORDERING, &ATTR_KEY_MOJITO_ORDERING_FORM),
        (
            &ATTR_KEY_FAILURE_ORDERING,
            &ATTR_KEY_MOJITO_FAILURE_ORDERING_FORM,
        ),
        (&ATTR_KEY_SYNCSCOPE, &ATTR_KEY_MOJITO_SYNCSCOPE_FORM),
    ]
}

/// Whether `attribute` holds no type or parameter a binding replaces, or
/// one MIR's walk leaves: a contract's or callee's own declarations, a
/// selecting bound, a constant's form gap (replaced with its constant).
fn left(attribute: &dyn pliron::attribute::Attribute) -> bool {
    attribute.is::<OperatorCallAttr>()
        || attribute.is::<ConstFormAttr>()
        || attribute.is::<SourceSitesAttr>()
        || attribute.is::<SpanAttr>()
        || attribute.is::<UniquedLocAttr>()
        || attribute.is::<TryErrorSlotsAttr>()
        || attribute.is::<CmpPredicateAttr>()
        || attribute.is::<CmpPredAttr>()
        || attribute.is::<TypeConventionAttr>()
        || attribute.is::<AtomicOrderingAttr>()
        || attribute.is::<AtomicBinOpAttr>()
        || attribute.is::<BodyAttr>()
        || attribute.is::<StringAttr>()
        || attribute.is::<IdentifierAttr>()
        || attribute.is::<IntegerAttr>()
        || attribute.is::<BoolAttr>()
        || attribute.is::<UnitAttr>()
        || attribute.is::<GivenNamesAttr>()
}

/// Fold the parameter constants the substitution closed in the instance
/// `op`, of `caller`'s call, each `comptime if` whose one condition closed
/// purged first, as MIR's `fold_parameter_constants` does; `exported` is
/// the instance as it stands, whose register types the folds read.
fn fold_parameter_constants(
    ctx: &mut Context,
    (op, caller): (Ptr<Operation>, &str),
    params: &ExportContext,
    exported: &MirFunction,
) -> Result<()> {
    for block in region_blocks(ctx, op) {
        fold_block(ctx, (block, caller), params, exported)?;
    }
    Ok(())
}

fn fold_block(
    ctx: &mut Context,
    (block, caller): (Ptr<BasicBlock>, &str),
    params: &ExportContext,
    exported: &MirFunction,
) -> Result<()> {
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    for op in ops {
        if let Some(comptime_if) = Operation::get_op::<ComptimeIfOp>(op, ctx) {
            purge_closed_arm(ctx, comptime_if, params)?;
        }
        for region in region_blocks(ctx, op) {
            fold_block(ctx, (region, caller), params, exported)?;
        }
        if op.deref(ctx).num_regions() != 0 {
            continue;
        }
        fold_constants(ctx, op, params, exported)?;
    }
    Ok(())
}

/// Fold each closed constant of `op` as MIR's `fold_parameter_constant`
/// folds its instruction's: a `kgen.param_constant`'s value into the
/// constant its result reads it as, and a closed intrinsic name,
/// side-effect flag, ordering, scope, or fast-math flag into its value.
fn fold_constants(
    ctx: &Context,
    op: Ptr<Operation>,
    params: &ExportContext,
    exported: &MirFunction,
) -> Result<()> {
    let is_constant = Operation::is_op::<ParamConstantOp>(op, ctx);
    for (value_key, form_key) in constant_keys() {
        // An index, an inline count, and a message stay as the
        // substitution left them, and only a constant op's value folds.
        let unfolded = [&ATTR_KEY_INDEX, &ATTR_KEY_INLINE_COUNT, &ATTR_KEY_MESSAGE];
        if unfolded.contains(&value_key) || (*value_key == ATTR_KEY_VALUE && !is_constant) {
            continue;
        }
        let Some(constant) = constant_of(ctx, op, value_key, form_key) else {
            continue;
        };
        let k = export_constant(ctx, params, &constant)?;
        let mut folded = k.clone();
        let ty = if is_constant {
            let result = op.deref(ctx).get_result(0);
            if let Const::Param(expr) = &folded
                && expr.as_constant().is_some()
            {
                let reg = value_register(ctx, result)?;
                folded = parameter_constant(expr, exported.reg_types.get(&reg));
            }
            result.get_type(ctx)
        } else {
            fold_closed_value(&mut folded);
            constant.value.ty(ctx)
        };
        if folded != k {
            let constant: Constant = import_constant(ctx, &folded, ty)?;
            replace_constant(ctx, op, value_key, form_key, constant);
        }
    }
    Ok(())
}

/// Close the one condition of `comptime_if` the substitution decided, and
/// make its dead arm one block holding `hlcf.unreachable`, as MIR's
/// `purge_closed_comptime_arm` leaves it.
fn purge_closed_arm(
    ctx: &mut Context,
    comptime_if: ComptimeIfOp,
    params: &ExportContext,
) -> Result<()> {
    let Some(conds) = comptime_if.conds(ctx) else {
        return Ok(());
    };
    let mut values = conds
        .iter()
        .map(|cond| export_const(ctx, params, cond))
        .collect::<Result<Vec<Const>>>()?;
    let Some(closed) = closed_comptime_condition(&mut values) else {
        return Ok(());
    };
    let op = comptime_if.get_operation();
    let conds = values
        .iter()
        .map(|value| import_const(ctx, value).map(Into::into))
        .collect::<Result<Vec<pliron::attribute::AttrObj>>>()?;
    op.deref_mut(ctx)
        .attributes
        .set(ATTR_KEY_CONDS.clone(), VecAttr::new(conds));
    let dead = usize::from(closed);
    let region = op.deref(ctx).get_region(dead);
    let blocks: Vec<Ptr<BasicBlock>> = region.deref(ctx).iter(ctx).collect();
    for block in blocks {
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        for inner in ops.into_iter().rev() {
            Operation::erase(inner, ctx);
        }
        if block != region.deref(ctx).iter(ctx).next().unwrap_or(block) {
            BasicBlock::erase(block, ctx);
        }
    }
    let entry = region.deref(ctx).iter(ctx).next();
    if let Some(entry) = entry {
        let unreachable: UnreachableOp = new_op(ctx, Vec::new(), Vec::new(), 0);
        unreachable.get_operation().insert_at_back(entry, ctx);
    }
    Ok(())
}

/// Mint the index constant of each destroy through `Deinitable`'s witness
/// at a closed type the instance `op` holds, in MIR's order, named from
/// `next` on, as MIR's `fold_destroy_witnesses` folds the call into the
/// unnamed destroy of its element ([`fold_destroy_witness`]).
fn fold_destroy_witnesses(
    ctx: &mut Context,
    op: Ptr<Operation>,
    params: &ExportContext,
    next: &mut u32,
) -> Result<()> {
    let mut calls = Vec::new();
    for call in mir_ordered_ops(ctx, op)
        .into_iter()
        .filter_map(|inner| destroy_witness(ctx, inner))
    {
        let Some(witness) = call.callee(ctx) else {
            continue;
        };
        if !is_symbolic(&export_type(ctx, params, witness.type_value)?) {
            calls.push(call);
        }
    }
    if calls.is_empty() {
        return Ok(());
    }
    let types = TrivialTypes::new(MirDeclarations::default());
    let callees = Callees::default();
    let constants = |_: &Context, _: Value| None;
    let mut rewriter =
        PatternRewriter::numbered_from(FoldAdaptor::new(&types, &callees, &constants), Some(*next));
    for call in calls {
        fold_destroy_witness(ctx, &mut rewriter, call)?;
    }
    *next = rewriter.next_register().unwrap_or(*next);
    Ok(())
}

/// Fold each witness lookup the binding closed in the instance `op`, of
/// `caller`'s call, in MIR's order, as MIR's `fold_witnesses` folds each
/// instruction ([`fold_witness_at`]); `folded` is the instance as it
/// stands, whose register types the rule reads. An op the rule rewrites is
/// made again from the instruction it writes, at the op's location.
fn fold_witnesses(
    ctx: &mut Context,
    (op, caller): (Ptr<Operation>, &str),
    params: &ExportContext,
    (folded, declarations): (&MirFunction, &MirDeclarations),
) -> Result<()> {
    for inner in mir_ordered_ops(ctx, op) {
        let candidate = inner.deref(ctx).num_regions() == 0
            && (Operation::is_op::<CallParamOp>(inner, ctx)
                || Operation::is_op::<CallMethodOp>(inner, ctx)
                || Operation::is_op::<OperatorCallOp>(inner, ctx));
        if !candidate {
            continue;
        }
        let mut rewritten = export_instruction(ctx, params, caller, inner)?;
        if fold_witness_at(&mut rewritten, folded, declarations) {
            remake(ctx, (inner, caller), rewritten, (folded, declarations))?;
        }
    }
    Ok(())
}

/// Rewrite each lone instruction of the instance `op`, of `caller`'s
/// call, by `rule`, writing back what a binding read changes, where the
/// rule says it rewrote the instruction: a selecting bound, and a call's
/// parameter declarations and argument names.
fn rewrite_instructions(
    ctx: &Context,
    (op, caller): (Ptr<Operation>, &str),
    params: &ExportContext,
    mut rule: impl FnMut(&mut MirInstr) -> bool,
) -> Result<()> {
    for inner in nested_ops(ctx, op) {
        let read = {
            let operation = inner.deref(ctx);
            operation.num_regions() == 0
                && operation.attributes.0.values().any(|attribute| {
                    attribute.is::<MethodCallAttr>()
                        || attribute.is::<OperatorCallAttr>()
                        || attribute.is::<CallIndirectAttr>()
                        || attribute.is::<CallParamAttr>()
                })
        };
        if !read {
            continue;
        }
        let mut rewritten = export_instruction(ctx, params, caller, inner)?;
        if rule(&mut rewritten) {
            write_back(ctx, inner, &rewritten)?;
        }
    }
    Ok(())
}

/// Write `instruction`'s selecting bound, parameter declarations, and
/// argument names back onto `op`, the call it was exported from.
fn write_back(ctx: &Context, op: Ptr<Operation>, instruction: &MirInstr) -> Result<()> {
    let (refined_bound, contract) = match instruction {
        MirInstr::MethodCall {
            refined_bound,
            param_decls,
            param_arg_regs,
            ..
        } => (
            Some(refined_bound.as_deref()),
            Some((param_decls, param_arg_regs)),
        ),
        MirInstr::BinOp { refined_bound, .. } => (Some(refined_bound.as_deref()), None),
        MirInstr::CallIndirect {
            param_decls,
            param_arg_regs,
            ..
        }
        | MirInstr::CallParam {
            param_decls,
            param_arg_regs,
            ..
        } => (None, Some((param_decls, param_arg_regs))),
        _ => (None, None),
    };
    let contract = contract
        .map(|(decls, args)| {
            Ok::<_, pliron::result::Error>((
                import_generator(ctx, decls, NoneType::get(ctx).into())?,
                import_param_args(ctx, args)?.0,
            ))
        })
        .transpose()?;
    let keys: Vec<Identifier> = op.deref(ctx).attributes.0.keys().cloned().collect();
    let mut operation = op.deref_mut(ctx);
    for key in keys {
        let Some(attribute) = operation.attributes.0.get_mut(&key) else {
            continue;
        };
        if let Some(call) = attribute.downcast_mut::<MethodCallAttr>() {
            if let Some(bound) = refined_bound {
                call.refined_bound = OptionalBound::import(bound);
            }
            if let Some((decls, args)) = &contract {
                call.param_decls = *decls;
                call.param_args.clone_from(args);
            }
        } else if let Some(call) = attribute.downcast_mut::<OperatorCallAttr>() {
            if let Some(bound) = refined_bound {
                call.refined_bound = OptionalBound::import(bound);
            }
        } else if let Some(call) = attribute.downcast_mut::<CallIndirectAttr>() {
            if let Some((decls, args)) = &contract {
                call.param_decls = *decls;
                call.param_args.clone_from(args);
            }
        } else if let Some(call) = attribute.downcast_mut::<CallParamAttr>()
            && let Some((decls, args)) = &contract
        {
            call.param_decls = *decls;
            call.param_args.clone_from(args);
        }
    }
    Ok(())
}
