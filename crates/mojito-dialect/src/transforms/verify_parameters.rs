//! `verify-parameters`: upstream's `VerifyParameters`
//! (`lib/Transforms/VerifyParameters.cpp`), over a module's struct and
//! trait declarations and its `kgen.generator` ops.
//!
//! It holds each parameter a declaration names to the parameter's
//! declaration, as upstream's `ParameterUseDefGraph::verify` does, then
//! each symbol use ([`verify_symbol_uses`]):
//!
//! - **A use by name** names a parameter declared around it, at the type it
//!   is declared with: one of the function, of a declaration the function is
//!   nested in, or of the struct whose method it is; the binder of an
//!   `hlcf.comptime_for`, inside the loop; or one a function type around the
//!   use declares. A binder is its owner and slot, so its spelling does not
//!   matter. A callable contract spells binders of its own, which nothing
//!   declares ([`is_contract_binder`]).
//! - **A use by index** (upstream's `ParamIndexRefAttr`) counts the
//!   signatures around it and the parameters of the one it reaches.
//! - **An expression** has the type its slot holds, and none keeps a hole,
//!   an unsolved parameter, or an application whose result is no value.
//! - **A struct type** names a declared struct and holds one argument per
//!   parameter at the parameter's own position, upstream's
//!   `LIT::StructType::verifySymbolUses`.
//! - **A parameter or an argument `remove-unused-params` removed** is one
//!   nothing in the body reads. Upstream rewrites the body and its callers
//!   where Mojito records the removal on the generator's `mojito.body`, so
//!   the census runs again on the removals recorded there
//!   ([`identify_unused_arguments`], [`ReducedBody::unread_parameters`]).
//!
//! An origin's binders are not looked at, and neither is an inflated
//! function's declaration ([`is_inflated_function_name`]): both name
//! binders nothing declares. A `kgen.extern_generator` holds no region, so
//! upstream's walk of each `DeclInterface`'s regions passes it by too.
//!
//! The pass changes nothing. Upstream's `simplifyParameters`, which
//! propagates each trivial parameter it verified, is not ported.

use std::collections::{HashMap, HashSet};

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};

use mojito_symbol::symbol::is_inflated_function_name;
use mojito_types::param_expr::{COMPTIME_FOR_OWNER, ParamId};
use mojito_types::types::{Ty, address_space_ty, binds_pack_elementwise, simd_length_ty};

use crate::attr_type_walker::{HeldPart, held_parts};
use crate::export::{body_removals, export_declarations, export_function_declaration, param_id};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::ComptimeForOp;
use crate::kgen::call::verify_symbol_uses;
use crate::kgen::constant::{Constant, ConstantAttr};
use crate::kgen::declared_params::{DeclaredParam, DeclaredParams, computed_spread};
use crate::kgen::module::{struct_decls, trait_decls};
use crate::kgen::ops::{GeneratorOp, Signature};
use crate::kgen::param::domain::{
    closed_type, holds_value, is_list_of, is_trait_metatype, is_type, is_type_list,
    is_unresolved_struct, same_kind, spelled, vector,
};
use crate::kgen::param::order::same_type;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::param::{
    ParamKey, ParamPayload, PayloadBinder, PayloadNode, canonical_operator, spelled_param,
};
use crate::kgen::parameter_evaluator::ParameterEvaluator;
use crate::kgen::pog::{
    ConstraintKey, ConstraintOwner, ConstraintPayload, DeclExtra, OptionalNumber, OptionalType,
    PayloadOperand, PogDefault,
};
use crate::kgen::types::{
    self, FuncType, GeneratorType, ParamListType, ParamType, ParamTypeBody, PointerType,
    SimdDtypeSlot, SimdType, SimdWidthSlot, TypeType,
};
use crate::kgen::utils::{elements, function, signature_types, space_expr};
use crate::lit::structs::StructDeclOp;
use crate::lit::traits::TraitDeclOp;
use crate::lit::types::{MetaType, OriginMutSlot, OriginType, RefPackType, RefType, StructType};
use crate::lit::var::VarDeclOp;
use crate::mojito::call::OptionalParam;
use crate::mojito::constant::PayloadConstForm;
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_FN_DECL, BodyAttr, ConditionsAttr, FnDeclAttr, IndexType,
    PayloadAssociatedParameter,
};
use crate::parameter_rules::method_struct;
use crate::pop::memory::{StackAllocationOp, pointer_struct};
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::rewriter::{nested_ops, region_blocks};
use crate::transforms::callee_reads::call_target;
use crate::transforms::callees::Callees;
use crate::transforms::forward_view::Body;
use crate::transforms::trivial_types::TrivialTypes;
use crate::transforms::unused_arguments::identify_unused_arguments;
use crate::transforms::unused_parameters::ReducedBody;
use crate::types::{ExportContext, PayloadAddressSpace, PayloadTyArg, dyn_cast, isa};

/// The name the pass is registered under.
pub const PASS_NAME: &str = "verify-parameters";

/// The pass over a module ([`verify_parameters`]).
pub struct VerifyParametersPass;

impl Pass for VerifyParametersPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        verify_parameters(ctx, module)?;
        Ok(PassResult::default())
    }
}

/// Verify each parameter the declarations and the generators of `module`
/// name, then each symbol use.
///
/// # Errors
///
/// The first use that does not hold, naming the declaration it is in, and
/// an attribute of a kind no op of a body carries.
pub fn verify_parameters(ctx: &Context, module: ModuleOp) -> Result<()> {
    let params = ExportContext::default();
    let declarations = export_declarations(ctx, &params, module, &|_| None)?;
    let types = &TrivialTypes::of_module(ctx, module, declarations)?;
    let declaration = |name: &str, held: Held| match held {
        Ok(()) => Ok(()),
        Err(finding) => input_err!(module.loc(ctx), "`{name}`: {finding}"),
    };
    for (name, structure) in struct_decls(ctx, module)? {
        if !is_inflated_function_name(&name) {
            declaration(&name, verify_struct(ctx, structure, types))?;
        }
    }
    for (name, declared) in trait_decls(ctx, module)? {
        declaration(&name, verify_trait(ctx, declared, types))?;
    }
    let callees = &Callees::of(types.module());
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if !Operation::is_op::<GeneratorOp>(op, ctx) {
            continue;
        }
        let signature = Signature::of(ctx, op)?;
        GeneratorVerifier {
            ctx,
            signature: &signature,
            types,
            callees,
            loops: nested_ops(ctx, op)
                .into_iter()
                .filter_map(|op| Operation::get_op::<ComptimeForOp>(op, ctx))
                .map(|looped| loop_binder(ctx, looped))
                .collect::<Result<_>>()?,
        }
        .generator(op)?;
    }
    verify_symbol_uses(ctx, module, &|_| None)
}

/// Whether the uses read so far hold: the first that does not, in words.
type Held = std::result::Result<(), String>;

/// The parameters declared around a body or a declaration, each with the
/// type it is declared with.
type Scope = HashMap<ParamId, TypeHandle>;

/// The parameters each use in the function `name` may name: its own and
/// its regions', each declaration's it is nested in, and those of the
/// struct whose method the outermost one is.
fn function_scope(ctx: &Context, name: &str, types: &TrivialTypes) -> Result<Scope> {
    let mut scope = Scope::new();
    let mut link = types.module().callee(ctx, name)?;
    while let Some(callee) = link {
        for declared in [callee.signature, callee.region_binders] {
            if let Some(generator) = dyn_cast::<GeneratorType>(ctx, declared) {
                scope.extend(binders(ctx, &generator));
            }
        }
        link = callee
            .declaration
            .enclosing
            .as_deref()
            .map(|enclosing| types.module().callee(ctx, enclosing))
            .transpose()?
            .flatten();
    }
    if let Some((_, params)) = method_struct(ctx, name, types.module())? {
        scope.extend(binders(ctx, &params));
    }
    Ok(scope)
}

/// Each parameter `generator` declares by its identity, with the type it is
/// declared with.
fn binders(ctx: &Context, generator: &GeneratorType) -> Vec<(ParamId, TypeHandle)> {
    DeclaredParams::new(ctx, generator)
        .params()
        .iter()
        .map(|param| (param.param_id(), param.value_type(ctx)))
        .collect()
}

/// The uses in `structure`'s declaration: in its parameters, its fields, its
/// conformances' conditions, and its compile-time members, each of which
/// declares parameters of its own.
fn verify_struct(ctx: &Context, structure: StructDeclOp, types: &TrivialTypes) -> Held {
    let Some(generator) = structure.generator(ctx) else {
        return Err("its parameters are a `!kgen.generator`".to_string());
    };
    let scope: Scope = binders(ctx, &generator).into_iter().collect();
    let uses = &mut ParameterCollector::new(ctx, &scope, types);
    uses.param_decls(&generator, |_| Ok(()))
        .map_err(within("its parameters"))?;
    for (name, ty) in structure.fields(ctx) {
        uses.ty(ty).map_err(within(format!("field `{name}`")))?;
    }
    let answers = structure.conformances(ctx).into_iter().filter_map(|table| {
        let ConditionsAttr(conditions) = table.conditions(ctx)?;
        Some((table.trait_name(ctx)?, conditions))
    });
    for (trait_name, conditions) in answers.chain(structure.declared_conformances(ctx)) {
        conditions
            .into_iter()
            .try_for_each(|condition| uses.constraint(condition))
            .map_err(within(format!("its conformance to `{trait_name}`")))?;
    }
    let member = |name: &str| within(format!("member `{name}`"));
    for alias in structure.aliases(ctx) {
        let held = match (alias.type_value(ctx), alias.param_value(ctx)) {
            (Some(ty), _) => uses.ty(ty),
            (None, Some(value)) => uses.expression(value.0),
            (None, None) => Ok(()),
        };
        let name = alias.param_decl(ctx).map(|decl| decl.binder.name);
        held.map_err(member(&name.unwrap_or_default()))?;
    }
    let (member_types, member_values) = structure.parameterized_members(ctx);
    for declared in &member_types {
        let params = declared.params.iter().map(Slot::of_member).collect();
        uses.signature(params, |uses| uses.ty(declared.template))
            .map_err(member(&declared.name))?;
    }
    for declared in &member_values {
        let Some(generator) = dyn_cast::<GeneratorType>(ctx, declared.params) else {
            continue;
        };
        uses.param_decls(&generator, |uses| uses.expression(declared.body))
            .map_err(member(&declared.name))?;
    }
    Ok(())
}

/// The uses in `declared`'s declaration: in its parameters, and in each
/// requirement's signature, under the requirement's own parameters.
fn verify_trait(ctx: &Context, declared: TraitDeclOp, types: &TrivialTypes) -> Held {
    let Some(generator) = declared.generator(ctx) else {
        return Err("its parameters are a `!kgen.generator`".to_string());
    };
    let scope: Scope = binders(ctx, &generator).into_iter().collect();
    let uses = &mut ParameterCollector::new(ctx, &scope, types);
    uses.param_decls(&generator, |_| Ok(()))
        .map_err(within("its parameters"))?;
    for requirement in declared.requirements(ctx) {
        let signature = Signature::of(ctx, requirement.get_operation())
            .map_err(|error| error.disp(ctx).to_string())?;
        let name = requirement.source_name(ctx).unwrap_or(signature.symbol);
        uses.ty(signature.func_type_generator)
            .map_err(within(format!("requirement `{name}`")))?;
    }
    Ok(())
}

/// A finding made in `role`, in words.
fn within(role: impl Into<String>) -> impl FnOnce(String) -> String {
    let role = role.into();
    move |finding| format!("{role}: {finding}")
}

/// Why `args`, the arguments of an instance of the struct `name` declaring
/// `declared`, are not one per declared parameter, each origin at an origin
/// parameter's position; `None` when they are.
///
/// A struct that spells its pack element by element
/// ([`binds_pack_elementwise`]) holds as many arguments as the pack does
/// elements, where upstream holds the pack's one list.
fn misplaced_argument(
    ctx: &Context,
    name: &str,
    declared: &DeclaredParams<'_>,
    args: &[PayloadTyArg],
) -> Option<String> {
    let params = declared.params();
    let counted = args.len() == params.len()
        || (binds_pack_elementwise(name) && (!args.is_empty() || declared.is_sole_type_pack(ctx)));
    if !counted {
        return Some(format!(
            "struct type `{name}` holds {} arguments where `{name}` declares {} parameters",
            args.len(),
            params.len()
        ));
    }
    params
        .iter()
        .zip(args)
        .position(|(param, argument)| {
            param.is_origin() != matches!(argument, PayloadTyArg::Origin { .. })
        })
        .map(|position| {
            format!(
                "struct type `{name}` holds at position {position} an argument out of place for \
                 its parameter `{}`",
                params[position].pog.name
            )
        })
}

/// An origin parameter of `generator` whose `_mlir_origin=` names a raw
/// origin the list does not declare raw, in words.
///
/// Upstream's `Origin[_mlir_origin=r]` requires `r` to be a
/// `_LitOriginTypeOfMut` parameter.
fn misnamed_raw_origin(generator: &GeneratorType) -> Option<String> {
    let declares_raw = |raw: &u32| {
        generator.decls.iter().any(
            |decl| matches!(decl, DeclExtra::Origin { origin, lit: true, .. } if origin == raw),
        )
    };
    let mut declared = generator.decls.iter().zip(&generator.params.pogs);
    declared.find_map(|(decl, pog)| match decl {
        DeclExtra::Origin {
            mlir_origin: OptionalNumber::Some(raw),
            ..
        } if !declares_raw(raw) => Some(format!(
            "origin parameter `{}` names raw origin #{raw}, which its list does not declare raw",
            pog.name
        )),
        _ => None,
    })
}

/// Whether a callable contract or a witness request spells a binder of `owner`
/// (`$contract`, `$callable:…`, `$synthetic:…`), which the construct holding
/// it binds and no declaration does. A `comptime for`'s binder is no such
/// one: its loop declares it.
fn is_contract_binder(owner: &str) -> bool {
    owner.starts_with('$') && !owner.starts_with(COMPTIME_FOR_OWNER)
}

/// The binder `looped` declares, with the type its sequence gives it.
fn loop_binder(ctx: &Context, looped: ComptimeForOp) -> Result<(ParamId, TypeHandle)> {
    let decl = looped.sequence(ctx)?.param_decl;
    Ok((binder_id(&decl.binder), decl.ty))
}

/// The identity of the parameter `binder` names.
fn binder_id(binder: &PayloadBinder) -> ParamId {
    ParamId::new(&binder.owner, binder.slot as usize)
}

/// Whether `op` declares a slot of its function.
///
/// Every slot is declared at the function's head, one a `comptime for`'s
/// body holds included, so its type may name the binder of a loop it is
/// outside of. Upstream declares a loop body's variable in the loop (R3529).
fn is_slot(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<VarDeclOp>(op, ctx) || Operation::is_op::<StackAllocationOp>(op, ctx)
}

/// The verifier of one `kgen.generator`, its signature and its body.
struct GeneratorVerifier<'a> {
    ctx: &'a Context,
    signature: &'a Signature,
    types: &'a TrivialTypes,
    callees: &'a Callees,
    /// The binder of each `hlcf.comptime_for` of the body, by which a slot's
    /// type may name one ([`is_slot`]).
    loops: Scope,
}

impl GeneratorVerifier<'_> {
    /// Verify the generator `op`: its signature, its body, and its recorded
    /// removals.
    fn generator(&self, op: Ptr<Operation>) -> Result<()> {
        let ctx = self.ctx;
        let scope = function_scope(ctx, &self.signature.symbol, self.types)?;
        let declared = op
            .deref(ctx)
            .attributes
            .get::<FnDeclAttr>(&ATTR_KEY_MOJITO_FN_DECL)
            .is_some();
        if declared {
            let generator = self.signature.func_type_generator;
            self.held(op, self.uses(&scope).function_signature(generator))?;
        }
        self.regions(op, &scope, &mut HashSet::new())?;
        if declared { self.removals(op) } else { Ok(()) }
    }

    /// Verify the regions of `op`, under `scope`: each block argument's type
    /// and each op. A type in `seen` holds under `scope` already.
    fn regions(
        &self,
        op: Ptr<Operation>,
        scope: &Scope,
        seen: &mut HashSet<TypeHandle>,
    ) -> Result<()> {
        let ctx = self.ctx;
        for block in region_blocks(ctx, op) {
            for argument in block.deref(ctx).arguments() {
                self.value_ty(op, argument.get_type(ctx), scope, seen)?;
            }
            for inner in block.deref(ctx).iter(ctx) {
                self.op(inner, scope, seen)?;
            }
        }
        Ok(())
    }

    /// Verify `op`: its results' types, the parts of its attributes, and its
    /// regions.
    ///
    /// An `hlcf.comptime_for` declares its binder for its regions and for
    /// the attributes that step through its sequence, upstream's generators
    /// over the iterator, and not for the sequence's start.
    fn op(&self, op: Ptr<Operation>, scope: &Scope, seen: &mut HashSet<TypeHandle>) -> Result<()> {
        let ctx = self.ctx;
        for result in op.deref(ctx).results() {
            let ty = result.get_type(ctx);
            if is_slot(ctx, op) && !self.loops.is_empty() {
                let mut slots = self.loops.clone();
                slots.extend(scope.clone());
                self.value_ty(op, ty, &slots, &mut HashSet::new())?;
            } else {
                self.value_ty(op, ty, scope, seen)?;
            }
        }
        let Some(looped) = Operation::get_op::<ComptimeForOp>(op, ctx) else {
            for part in held_parts(ctx, op)? {
                self.attribute(op, &part, scope)?;
            }
            return self.regions(op, scope, seen);
        };
        let start = looped.sequence(ctx)?.initial;
        self.held(op, self.uses(scope).expression(start.0))?;
        let mut inner = scope.clone();
        inner.extend([loop_binder(ctx, looped)?]);
        for part in held_parts(ctx, op)? {
            self.attribute(op, &part, &inner)?;
        }
        self.regions(op, &inner, &mut HashSet::new())
    }

    /// Verify `ty`, the type of a value `op` defines, unless `seen` holds it.
    fn value_ty(
        &self,
        op: Ptr<Operation>,
        ty: TypeHandle,
        scope: &Scope,
        seen: &mut HashSet<TypeHandle>,
    ) -> Result<()> {
        if !seen.insert(ty) {
            return Ok(());
        }
        self.held(op, self.uses(scope).ty(ty))
    }

    /// Verify `part`, one of the attributes of `op`.
    ///
    /// A call's contract restates its callee's parameters as the callee
    /// declares them, so their types name the callee's and its struct's,
    /// which the call's own arguments bind.
    fn attribute(&self, op: Ptr<Operation>, part: &HeldPart, scope: &Scope) -> Result<()> {
        let callee = if matches!(part, HeldPart::ParamDecls(_)) {
            call_target(self.ctx, op)
                .map(|callee| function_scope(self.ctx, &callee, self.types))
                .transpose()?
        } else {
            None
        };
        self.held(op, self.part(part, callee.as_ref().unwrap_or(scope)))
    }

    /// The uses in `part`, an attribute under `scope`.
    fn part(&self, part: &HeldPart, scope: &Scope) -> Held {
        let ctx = self.ctx;
        let mut uses = self.uses(scope);
        match part {
            HeldPart::Symbol(_) => Ok(()),
            HeldPart::Constant(constant) => uses.constant(constant),
            HeldPart::Condition(value) | HeldPart::Index(value) | HeldPart::Expression(value) => {
                uses.expression(value.0)
            }
            HeldPart::Binder(binder) => uses.reference(binder, None),
            HeldPart::Type(ty) => uses.ty(*ty),
            HeldPart::TypeArgs(arguments) => uses.arguments(None, arguments),
            HeldPart::ParamArgs(arguments) => {
                arguments
                    .iter()
                    .try_for_each(|argument| match argument.expr {
                        OptionalParam::Some(value) => uses.expression(value),
                        OptionalParam::Absent => Ok(()),
                    })
            }
            HeldPart::ParamDecls(decls) => dyn_cast::<GeneratorType>(ctx, *decls)
                .map_or(Ok(()), |decls| uses.param_decls(&decls, |_| Ok(()))),
            HeldPart::Witness(witness) => uses.ty(witness.type_value),
        }
    }

    /// Verify that the body of the generator `op` reads no argument and no compile-time parameter its
    /// `mojito.body` records as removed, given the removals of its callees
    /// recorded beside them.
    fn removals(&self, op: Ptr<Operation>) -> Result<()> {
        let ctx = self.ctx;
        let (removed_args, removed_params) = body_removals(ctx, op);
        if removed_args.is_empty() && removed_params.is_empty() {
            return Ok(());
        }
        let recorded = op
            .deref(ctx)
            .attributes
            .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
            .cloned();
        let Some((recorded, entry)) = recorded.zip(region_blocks(ctx, op).first().copied()) else {
            return Ok(());
        };
        let callee_args = |callee: &str| {
            let mut entries = recorded.callee_removed_args.iter();
            let entry = entries.find(|entry| entry.callee == callee)?;
            Some(entry.args.as_slice())
        };
        let unused = identify_unused_arguments(ctx, op, self.callees, self.types, &callee_args)?;
        if let Some(slot) = removed_args.iter().find(|slot| !unused.contains(slot)) {
            let finding = format!("argument {slot} is recorded as removed, but the body uses it");
            return self.held(op, Err(finding));
        }
        if removed_params.is_empty() {
            return Ok(());
        }
        let removed: HashMap<&str, Vec<ParamId>> = recorded
            .callee_removed_params
            .iter()
            .map(|entry| {
                let params = entry.params.iter().map(param_id).collect();
                (entry.callee.as_str(), params)
            })
            .collect();
        let params = self.types.params();
        let Some(declaration) = export_function_declaration(ctx, params, op, self.signature)?
        else {
            return Ok(());
        };
        let callee_params = |callee: &str| removed.get(callee).map(Vec::as_slice);
        let body = Body {
            ctx,
            function: op,
            ops: nested_ops(ctx, op),
            symbol: &self.signature.symbol,
            declaration: &declaration,
            callees: self.callees,
            types: self.types,
            destroy_indexes: &HashSet::new(),
        };
        let unread = ReducedBody::of(&body, entry, &removed_args, &callee_args)?
            .unread_parameters(&callee_params, &callee_params)?
            .unread;
        let read = removed_params.iter().find(|id| !unread.contains(id));
        self.held(
            op,
            read.map_or(Ok(()), |id| {
                Err(format!(
                    "parameter {} of `{}` is recorded as removed, but the body reads it",
                    id.slot, id.owner
                ))
            }),
        )
    }

    /// A reader of the uses in one part of a body, under `scope`.
    const fn uses<'s>(&'s self, scope: &'s Scope) -> ParameterCollector<'s> {
        ParameterCollector::new(self.ctx, scope, self.types)
    }

    /// `held` as a verdict on `op`.
    fn held(&self, op: Ptr<Operation>, held: Held) -> Result<()> {
        match held {
            Ok(()) => Ok(()),
            Err(finding) => input_err!(
                op.deref(self.ctx).loc(),
                "`{}`: `{}`: {finding}",
                self.signature.symbol,
                op_name(self.ctx, op)
            ),
        }
    }
}

/// One parameter of a signature around a use.
struct Slot {
    /// Its binder, when a use may name it.
    id: Option<ParamId>,
    /// The type it is declared with, when its declaration records one.
    ty: Option<TypeHandle>,
}

impl Slot {
    /// The declared parameter `param`.
    fn of(ctx: &Context, param: &DeclaredParam<'_>) -> Self {
        Self {
            id: Some(param.param_id()),
            ty: Some(param.value_type(ctx)),
        }
    }

    /// A parameterized associated type's parameter, whose record holds its
    /// binder and no type, and no binder either for an origin.
    fn of_member(parameter: &PayloadAssociatedParameter) -> Self {
        let id = match parameter {
            PayloadAssociatedParameter::Type(binder)
            | PayloadAssociatedParameter::Value(binder) => Some(binder_id(binder)),
            PayloadAssociatedParameter::Origin(_) => None,
        };
        Self { id, ty: None }
    }
}

/// A walk of the parameter uses in types and expressions, upstream's
/// `ParameterCollector`, which verifies each as it reads it.
struct ParameterCollector<'a> {
    ctx: &'a Context,
    /// The parameters declared around the walk.
    scope: &'a Scope,
    types: &'a TrivialTypes,
    /// The parameters of each signature the walk is inside, the innermost
    /// last.
    signatures: Vec<Vec<Slot>>,
}

impl<'a> ParameterCollector<'a> {
    const fn new(ctx: &'a Context, scope: &'a Scope, types: &'a TrivialTypes) -> Self {
        Self {
            ctx,
            scope,
            types,
            signatures: Vec::new(),
        }
    }

    /// The signature `declared` gives its function.
    fn function_signature(&mut self, declared: TypeHandle) -> Held {
        let ctx = self.ctx;
        if let Some(generator) = dyn_cast::<GeneratorType>(ctx, declared) {
            self.param_decls(&generator, |_| Ok(()))?;
        }
        function(ctx, declared).map_or(Ok(()), |function| self.function_ty(&function))
    }

    /// Run `walk` inside a signature of `parameters`.
    fn signature(&mut self, parameters: Vec<Slot>, walk: impl FnOnce(&mut Self) -> Held) -> Held {
        self.signatures.push(parameters);
        let held = walk(self);
        self.signatures.pop();
        held
    }

    /// The parameters `generator` declares, each under all of them, then
    /// `walk` inside the signature they make.
    fn param_decls(
        &mut self,
        generator: &GeneratorType,
        walk: impl FnOnce(&mut Self) -> Held,
    ) -> Held {
        if let Some(finding) = misnamed_raw_origin(generator) {
            return Err(finding);
        }
        let ctx = self.ctx;
        let declared = DeclaredParams::new(ctx, generator);
        let slots = declared.params().iter().map(|param| Slot::of(ctx, param));
        self.signature(slots.collect(), |uses| {
            for (index, param) in (0..).zip(declared.params()) {
                match param.decl {
                    DeclExtra::Type { callable_bound, .. } => {
                        if let OptionalType::Some(bound) = callable_bound {
                            uses.ty(*bound)?;
                        }
                    }
                    DeclExtra::Value { .. } => uses.ty(param.input)?,
                    DeclExtra::Origin { .. } => {}
                }
                match &param.pog.default {
                    PogDefault::Type(ty) => uses.ty(*ty)?,
                    PogDefault::Value(value) => uses.expression(*value)?,
                    _ => {}
                }
                for constraint in &generator.params.body_constraints {
                    if constraint.decl == ConstraintOwner::Decl(index) {
                        uses.constraint(constraint.constraint)?;
                    }
                }
            }
            walk(uses)
        })
    }

    /// The operands of a `where` clause's or a conformance's `constraint`.
    fn constraint(&mut self, constraint: ConstraintKey) -> Held {
        match constraint.get(self.ctx) {
            ConstraintPayload::WithMessage { condition, .. } => self.constraint(*condition),
            ConstraintPayload::Conforms { operand, .. }
            | ConstraintPayload::PackPredicate { operand, .. }
            | ConstraintPayload::Trivial { operand, .. } => self.operand(operand),
            ConstraintPayload::PackContains {
                operand: left,
                element: right,
            }
            | ConstraintPayload::Eq(left, right)
            | ConstraintPayload::Ne(left, right)
            | ConstraintPayload::Lt(left, right)
            | ConstraintPayload::Le(left, right)
            | ConstraintPayload::Gt(left, right)
            | ConstraintPayload::Ge(left, right) => {
                self.operand(left)?;
                self.operand(right)
            }
            ConstraintPayload::And(left, right) | ConstraintPayload::Or(left, right) => {
                self.constraint(*left)?;
                self.constraint(*right)
            }
            ConstraintPayload::Not(held) => self.constraint(*held),
            ConstraintPayload::Bool(_) => Ok(()),
        }
    }

    fn operand(&mut self, operand: &PayloadOperand) -> Held {
        match operand {
            PayloadOperand::Param(binder) => self.reference(binder, None),
            PayloadOperand::Value(value) => self.value(value),
            PayloadOperand::Type(ty) => self.ty(*ty),
            PayloadOperand::PackLength(list) | PayloadOperand::Values(list) => {
                list.iter().try_for_each(|operand| self.operand(operand))
            }
            PayloadOperand::Expr(value) => self.expression(*value),
        }
    }

    /// The uses in the constant `constant`, with those in the receiver of a
    /// function's instance.
    fn constant(&mut self, constant: &Constant) -> Held {
        let ctx = self.ctx;
        let form = constant.form.as_ref().map(|form| &form.0);
        match (constant.closed(ctx), &constant.value) {
            (Some(PayloadValue::FuncSymbol { arguments, .. }), _) => {
                self.arguments(None, arguments)?;
                match form {
                    Some(PayloadConstForm::FunctionInstance(OptionalType::Some(receiver))) => {
                        self.ty(*receiver)
                    }
                    _ => Ok(()),
                }
            }
            (Some(value), _) => self.value(value),
            (None, ConstantAttr::Param(value)) => match form {
                Some(PayloadConstForm::NameList(ty)) => self.expression(value.retyped(ctx, *ty).0),
                _ => self.expression(value.0),
            },
            (None, ConstantAttr::UninitMem(_)) => Ok(()),
        }
    }

    fn ty(&mut self, ty: TypeHandle) -> Held {
        let ctx = self.ctx;
        if let Some(parameter) = dyn_cast::<ParamType>(ctx, ty) {
            return match &parameter.0 {
                ParamTypeBody::Binder {
                    binder,
                    callable_bound,
                    ..
                } => {
                    self.reference(binder, Some(TypeType::get(ctx).into()))?;
                    callable_bound.map_or(Ok(()), |bound| self.ty(bound))
                }
                ParamTypeBody::Assoc { base, args, .. } => {
                    self.ty(*base)?;
                    self.arguments(None, args)
                }
                ParamTypeBody::Expr(value) => self.type_expression(*value),
                ParamTypeBody::SelfType => Ok(()),
            };
        }
        if let Some(vector) = vector(ctx, ty) {
            let lane = closed_type(ctx, &Ty::dtype());
            return self.vector(&vector, &[lane], &[length(ctx)]);
        }
        // The storage may hold the raw attribute of either slot, as
        // upstream's `!pop.simd` does.
        if let Some(storage) = dyn_cast::<SimdType>(ctx, ty) {
            let widths = [length(ctx), IndexType::get(ctx).into()];
            let widths = match storage.dtype {
                SimdDtypeSlot::Address => &widths[..1],
                _ => &widths[..],
            };
            let lanes = [Ty::dtype(), Ty::kgen_dtype()].map(|ty| closed_type(ctx, &ty));
            return self.vector(&storage, &lanes, widths);
        }
        if let Some(origin) = dyn_cast::<OriginType>(ctx, ty) {
            return match &origin.0 {
                OriginMutSlot::Known(_) => Ok(()),
                OriginMutSlot::Expr(mutability) => {
                    let accepted = closed_type(ctx, &Ty::bool());
                    self.slot("mutability", *mutability, &[accepted])
                }
            };
        }
        if let Some(pointer) = pointer_struct(ctx, ty)
            && let Some(reference) = pointer.reference(ctx)
        {
            return self.pointee(reference.referent, &reference.address_space);
        }
        if let Some(applied) = dyn_cast::<StructType>(ctx, ty) {
            let StructType { symbol: name, args } = &*applied;
            let Some(structure) = self.types.module().lookup_struct(name) else {
                return Err(format!(
                    "struct type `{name}` names no struct the module or a package it links \
                     declares"
                ));
            };
            let generator = structure.generator(ctx);
            if let Some(generator) = &generator {
                let declared = DeclaredParams::new(ctx, generator);
                misplaced_argument(ctx, name, &declared, args).map_or(Ok(()), Err)?;
            }
            return self.arguments(generator.as_ref(), args);
        }
        if let Some(generator) = dyn_cast::<GeneratorType>(ctx, ty) {
            return self.param_decls(&generator, |uses| uses.ty(generator.body));
        }
        if let Some(function) = dyn_cast::<FuncType>(ctx, ty) {
            return self.function_ty(&function);
        }
        if let Some(pointer) = dyn_cast::<PointerType>(ctx, ty) {
            return self.pointee(pointer.element, &pointer.address_space);
        }
        if let Some(reference) = dyn_cast::<RefType>(ctx, ty) {
            return self.pointee(reference.referent, &reference.address_space);
        }
        if let Some(array) = dyn_cast::<ArrayType>(ctx, ty) {
            if let ArraySizeSlot::Expr(size) = array.size {
                self.slot("array size", size, &[IndexType::get(ctx).into()])?;
            }
            return self.ty(array.element);
        }
        if let Some(meta) = dyn_cast::<MetaType>(ctx, ty) {
            return self.ty(meta.0);
        }
        if let Some(list) = dyn_cast::<ParamListType>(ctx, ty) {
            return self.ty(list.0);
        }
        let pack = dyn_cast::<RefPackType>(ctx, ty).map(|pack| pack.elements.clone());
        // A literal struct or a reference pack spreads a list computed from
        // packs still open, as `VariadicPack._kgen_pack_with_pointer_type`
        // does.
        let spreads = pack.is_some() || isa::<types::StructType>(ctx, ty);
        let held = pack.or_else(|| elements(ctx, ty)).unwrap_or_default();
        if let [spread] = held.as_slice()
            && let Some(list) = computed_spread(ctx, *spread).filter(|_| spreads)
        {
            return self.slot("spread list", list, &[type_list_type(ctx)]);
        }
        held.into_iter().try_for_each(|ty| self.ty(ty))
    }

    fn function_ty(&mut self, function: &FuncType) -> Held {
        signature_types(self.ctx, function)
            .into_iter()
            .try_for_each(|ty| self.ty(ty))
    }

    /// A pointer's or a reference's address space, and the `element` it
    /// points to.
    fn pointee(&mut self, element: TypeHandle, address_space: &PayloadAddressSpace) -> Held {
        if let Some(space) = space_expr(address_space) {
            let accepted = closed_type(self.ctx, &address_space_ty());
            self.slot("address space", space, &[accepted])?;
        }
        self.ty(element)
    }

    /// The symbolic lane and width of `vector`, each of one of the types
    /// beside it.
    fn vector(&mut self, vector: &SimdType, lanes: &[TypeHandle], widths: &[TypeHandle]) -> Held {
        if let SimdDtypeSlot::Expr(dtype) = vector.dtype {
            self.slot("lane", dtype, lanes)?;
        }
        if let SimdWidthSlot::Expr(width) = vector.width {
            self.slot("width", width, widths)?;
        }
        Ok(())
    }

    /// The arguments `args` bind, to the parameters `declared` lists when the
    /// struct holding them declares some.
    ///
    /// A list computed from packs still open stands for every argument its
    /// pack binds, so the ones beside it are at no position of the list.
    fn arguments(&mut self, declared: Option<&GeneratorType>, args: &[PayloadTyArg]) -> Held {
        let ctx = self.ctx;
        let spread = |argument: &PayloadTyArg| match argument {
            PayloadTyArg::Ty(ty) => computed_spread(ctx, *ty),
            _ => None,
        };
        let open = |argument: &PayloadTyArg| matches!(argument, PayloadTyArg::Val(value) if value.get(ctx).node.as_constant().is_none());
        let types = declared
            .filter(|_| !args.iter().any(|argument| spread(argument).is_some()))
            .filter(|_| args.iter().any(open))
            .map(|declared| ArgumentTypes::new(ctx, declared, args));
        for (position, argument) in args.iter().enumerate() {
            if let Some(list) = spread(argument) {
                self.slot("spread list", list, &[type_list_type(ctx)])?;
                continue;
            }
            match argument {
                PayloadTyArg::Ty(ty) => self.ty(*ty)?,
                PayloadTyArg::Origin { .. } => {}
                PayloadTyArg::Val(value) => {
                    let expected = types.as_ref().and_then(|types| types.at(ctx, position));
                    self.value_argument(*value, expected)?;
                }
            }
        }
        Ok(())
    }

    /// The value argument `value`, of the type `expected` when its
    /// parameter's declaration gives one.
    fn value_argument(&mut self, value: ParamKey, expected: Option<TypeHandle>) -> Held {
        match (&value.get(self.ctx).node, expected) {
            (PayloadNode::TypeShape(ty), _) => self.ty(*ty),
            (PayloadNode::Constant(value), _) => self.value(value),
            (_, Some(expected)) => self.slot("value argument", value, &[expected]),
            (_, None) => self.expression(value),
        }
    }

    /// A closed value's types.
    fn value(&mut self, value: &PayloadValue) -> Held {
        match value {
            PayloadValue::Type(ty) => self.ty(*ty),
            PayloadValue::Tuple(values)
            | PayloadValue::List(values)
            | PayloadValue::Set {
                elements: values, ..
            } => values.iter().try_for_each(|value| self.value(value)),
            _ => Ok(()),
        }
    }

    /// An expression standing for a type. A trait is one too, whose own type
    /// is its metatype: `Trait` of `TypeList[Trait: type_of(AnyType), …]`.
    fn type_expression(&mut self, value: ParamKey) -> Held {
        let ctx = self.ctx;
        if is_trait_metatype(ctx, value.get(ctx).ty) {
            self.expression(value)
        } else {
            self.slot("dependent type", value, &[TypeType::get(ctx).into()])
        }
    }

    /// `value` in a type's or an argument's `slot`, which holds a value of
    /// one of the types `accepted`.
    ///
    /// A trait-valued parameter forwards to one whose bound its own refines
    /// (`g[Tr=Tr2]` over `Tr2: type_of(Copyable)`), which the checker proved.
    fn slot(&mut self, slot: &str, value: ParamKey, accepted: &[TypeHandle]) -> Held {
        let ctx = self.ctx;
        let ty = value.get(ctx).ty;
        let fits = |expected: &TypeHandle| {
            same_kind(ctx, ty, *expected)
                || (is_trait_metatype(ctx, ty) && is_trait_metatype(ctx, *expected))
                || is_list_of(ctx, ty, *expected)
        };
        if !accepted.iter().any(fits) {
            return Err(format!(
                "{slot} `{}` has type `{}`, not `{}`",
                spelled_param(ctx, value),
                spelled(ctx, ty),
                spelled(ctx, accepted[0])
            ));
        }
        self.expression(value)
    }

    /// The uses in `value` and in the expressions and types it holds.
    fn expression(&mut self, value: ParamKey) -> Held {
        let ctx = self.ctx;
        let ParamPayload { ty, node } = value.get(ctx);
        match node {
            PayloadNode::ListTabulate { count, element } => {
                self.expression(*count)?;
                let index = Slot {
                    id: None,
                    ty: Some(closed_type(ctx, &Ty::int())),
                };
                return self.signature(vec![index], |uses| uses.expression(*element));
            }
            PayloadNode::DeclRef(binder) => self.reference(binder, Some(*ty))?,
            PayloadNode::IndexRef { depth, index } => {
                self.index_reference((*depth, *index), *ty)?;
            }
            PayloadNode::Hole { .. } => {
                return Err(format!(
                    "`{}` holds an unbound hole",
                    spelled_param(ctx, value)
                ));
            }
            PayloadNode::Unsolved => {
                return Err(format!(
                    "`{}` holds an unsolved parameter",
                    spelled_param(ctx, value)
                ));
            }
            // A list of values is the sequence of a local display binding,
            // which an element or a length query reads.
            PayloadNode::Apply { .. } if !is_value_or_values(ctx, *ty) => {
                return Err(format!(
                    "`{}` applies to a `{}` result, not a value",
                    spelled_param(ctx, value),
                    spelled(ctx, *ty)
                ));
            }
            PayloadNode::Op { .. } => canonical_operator(ctx, value)?,
            PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty)) => {
                self.ty(*ty)?;
            }
            PayloadNode::Select { elements, .. } => {
                elements.iter().try_for_each(|ty| self.ty(*ty))?;
            }
            _ => {}
        }
        node.operands()
            .into_iter()
            .try_for_each(|operand| self.expression(operand))
    }

    /// The use of `binder`, at the type `used` when the use spells one.
    fn reference(&self, binder: &PayloadBinder, used: Option<TypeHandle>) -> Held {
        if is_contract_binder(&binder.owner) {
            return Ok(());
        }
        let (ctx, id) = (self.ctx, binder_id(binder));
        let inner = self
            .signatures
            .iter()
            .rev()
            .flatten()
            .find(|slot| slot.id.as_ref() == Some(&id));
        let declared = match inner {
            Some(slot) => slot.ty,
            None => Some(self.scope.get(&id).copied().ok_or_else(|| {
                format!(
                    "invalid use of parameter with no declaration `{}` of `{}`",
                    binder.name, binder.owner
                )
            })?),
        };
        let Some((used, declared)) = used.zip(declared) else {
            return Ok(());
        };
        // A pack's spread is its list binder's own `!kgen.param`, so a type
        // names a list there.
        let spreads = is_type(ctx, used) && is_type_list(ctx, declared);
        if spreads || same_type(ctx, used, declared) || is_unresolved_struct(ctx, used, declared) {
            return Ok(());
        }
        Err(format!(
            "reference to parameter `{}` with incorrect type `{}`: it is defined with type `{}`",
            binder.name,
            spelled(ctx, used),
            spelled(ctx, declared)
        ))
    }

    /// The use of the parameter `index` of the signature `depth` out from
    /// the innermost, at the type `used`.
    fn index_reference(&self, (depth, index): (u32, u32), used: TypeHandle) -> Held {
        let ctx = self.ctx;
        let Some(signature) = self.signatures.iter().rev().nth(depth as usize) else {
            return Err(if self.signatures.is_empty() {
                "index reference has no contextual signature".to_string()
            } else {
                format!(
                    "index reference depth {depth} exceeds depth of contextual signatures: {}",
                    self.signatures.len()
                )
            });
        };
        let Some(slot) = signature.get(index as usize) else {
            return Err(format!(
                "index reference {index} is out of bounds: referenced signature has {} input \
                 parameters",
                signature.len()
            ));
        };
        match slot.ty {
            Some(declared) if !same_type(ctx, declared, used) => Err(format!(
                "type of index reference {depth}.{index}, `{}`, does not match parameter type `{}`",
                spelled(ctx, used),
                spelled(ctx, declared)
            )),
            _ => Ok(()),
        }
    }
}

/// The type of a vector's length.
fn length(ctx: &Context) -> TypeHandle {
    closed_type(ctx, &simd_length_ty())
}

/// The type of a list of types.
fn type_list_type(ctx: &Context) -> TypeHandle {
    ParamListType::get(ctx, TypeType::get(ctx).into()).into()
}

/// Whether `ty` is a value's type, or a list of values'.
fn is_value_or_values(ctx: &Context, ty: TypeHandle) -> bool {
    holds_value(ctx, ty)
        || dyn_cast::<ParamListType>(ctx, ty).is_some_and(|list| holds_value(ctx, list.0))
}

/// The types a struct's value parameters have once an application's arguments
/// bind their siblings, which a parameter typed by one names (`v: T`, `t:
/// Tag[n=n]`), as upstream's `StructType::verifySymbolUses` rebinds each.
struct ArgumentTypes<'g> {
    declared: DeclaredParams<'g>,
    evaluator: ParameterEvaluator<'g>,
}

impl<'g> ArgumentTypes<'g> {
    fn new(ctx: &Context, generator: &'g GeneratorType, args: &[PayloadTyArg]) -> Self {
        let declared = DeclaredParams::new(ctx, generator);
        let mut evaluator = ParameterEvaluator::new();
        for (id, origin) in declared.origins(args) {
            evaluator.set_origin_binding(id, origin);
        }
        for (param, argument) in declared.aligned(args) {
            param.bind(ctx, argument, &mut evaluator);
        }
        Self {
            declared,
            evaluator,
        }
    }

    /// The type of the parameter at `position`, the declared one where a
    /// binding does not fit it; `None` when the parameter there is no value.
    fn at(&self, ctx: &Context, position: usize) -> Option<TypeHandle> {
        let param = self.declared.params().get(position)?;
        if !matches!(param.decl, DeclExtra::Value { .. }) {
            return None;
        }
        let ty = self.evaluator.rebound_type(ctx, param.input);
        Some(ty.unwrap_or(param.input))
    }
}
