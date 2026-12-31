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
//!   `LIT::StructType::verifySymbolUses`. An origin argument has the
//!   `!lit.origin<m>` its parameter does at the arguments beside it.
//! - **A type's member** names a declared trait.
//! - **A parameter or an argument `remove-unused-params` removed** is one
//!   nothing in the body reads. Upstream rewrites the body and its callers
//!   where Mojito records the removal on the generator's `mojito.body`, so
//!   the census runs again on the removals recorded there
//!   ([`identify_unused_arguments`], [`ReducedBody::unread_parameters`]).
//!
//! An origin parameter is named as any other, a positional collector's too. An
//! inflated function's declaration ([`is_inflated_function_name`])
//! names binders nothing declares, so it is not looked at. A
//! `kgen.extern_generator` holds no region, so upstream's walk of each
//! `DeclInterface`'s regions passes it by too.
//!
//! The pass changes nothing. Upstream's `simplifyParameters`, which
//! propagates each trivial parameter it verified, is not ported.

use pliron::attribute::verify_attr;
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

use mojito_symbol::symbol::{is_inflated_function_name, struct_template};

use crate::attr_type_walker::{HeldPart, held_parts};
use crate::export::{body_removals, param_id};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::ComptimeForOp;
use crate::kgen::call::{callee_symbol, verify_symbol_uses};
use crate::kgen::constant::{Constant, ConstantAttr};
use crate::kgen::declared_params::{DeclaredParam, DeclaredParams, computed_spread, named_in};
use crate::kgen::module::{Callee, struct_decls, trait_decls};
use crate::kgen::ops::{GeneratorOp, Signature};
use crate::kgen::param::attrs::{ParamIndexRefAttr, ParamListTabulateAttr, UnknownAttr};
use crate::kgen::param::binder::{COMPTIME_FOR_OWNER, ParamId};
use crate::kgen::param::domain::{
    holds_value, is_trait_metatype, is_type, is_type_list, is_unresolved_struct, same_kind,
    spelled, vector,
};
use crate::kgen::param::order::same_type;
use crate::kgen::param::struct_value::function_symbol;
use crate::kgen::param::type_attrs::GetWitnessAttr;
use crate::kgen::param::type_value::{as_type, open_type};
use crate::kgen::param::value::PayloadValue;
use crate::kgen::param::{ParamKey, PayloadBinder, canonical_operation, spelled_param};
use crate::kgen::parameter_evaluator::ParameterEvaluator;
use crate::kgen::pog::{
    ConstraintKey, ConstraintOwner, ConstraintPayload, DeclExtra, OptionalBinder, OptionalType,
    PayloadOperand, PogDefault,
};
use crate::kgen::types::{
    self, DTypeType, FuncType, GeneratorType, ParamListType, ParamType, ParamTypeBody, PointerType,
    SimdDtypeSlot, SimdType, SimdWidthSlot, TypeType,
};
use crate::kgen::utils::{elements, function, signature_types, space_expr};
use crate::library_names::binds_pack_elementwise;
use crate::lit::attrs::{LITStructAttr, StructExtractAttr};
use crate::lit::origin::{OriginMutCastAttr, named_parameter};
use crate::lit::signature::PayloadEnvironment;
use crate::lit::structs::StructDeclOp;
use crate::lit::traits::TraitDeclOp;
use crate::lit::types::{MetaType, OriginMutSlot, OriginType, RefPackType, RefType, StructType};
use crate::lit::var::VarDeclOp;
use crate::mangling::canonical_generic_callable;
use crate::mojito::call::OptionalParam;
use crate::mojito::constant::PayloadConstForm;
use crate::mojito::param::HoleAttr;
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_FN_DECL, BodyAttr, ConditionsAttr, FnDeclAttr, IndexType,
    PayloadAssociatedParameter,
};
use crate::named_types;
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
use crate::types::{PayloadAddressSpace, PayloadTyArg, dyn_cast, isa};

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
    let types = &TrivialTypes::of_module(ctx, module)?;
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
    verify_symbol_uses(ctx, module)
}

/// Whether the uses read so far hold: the first that does not, in words.
type Held = std::result::Result<(), String>;

/// The parameters declared around a body or a declaration, each with the
/// type it is declared with.
#[derive(Clone, Default)]
struct Scope {
    params: HashMap<ParamId, TypeHandle>,
}

impl Scope {
    /// Declare the parameters of `generator` too.
    fn declare(&mut self, ctx: &Context, generator: &GeneratorType) {
        for param in DeclaredParams::new(ctx, generator).params() {
            self.params.insert(param.param_id(), param.value_type(ctx));
        }
    }

    /// The parameters `generator` declares.
    fn of(ctx: &Context, generator: &GeneratorType) -> Self {
        let mut scope = Self::default();
        scope.declare(ctx, generator);
        scope
    }
}

/// The parameters each use in the function `name` may name: its own and
/// its regions', each declaration's it is nested in, and those of the
/// struct whose method the outermost one is.
fn function_scope(ctx: &Context, name: &str, types: &TrivialTypes) -> Result<Scope> {
    let mut scope = Scope::default();
    let mut link = types.module().callee(ctx, name)?;
    while let Some(callee) = link {
        for declared in [callee.signature, callee.region_binders] {
            if let Some(generator) = dyn_cast::<GeneratorType>(ctx, declared) {
                scope.declare(ctx, &generator);
            }
        }
        link = callee
            .enclosing
            .as_deref()
            .map(|enclosing| types.module().callee(ctx, enclosing))
            .transpose()?
            .flatten();
    }
    if let Some((_, params)) = method_struct(ctx, name, types.module())? {
        scope.declare(ctx, &params);
    }
    Ok(scope)
}

/// The uses in `structure`'s declaration: in its parameters, its fields, its
/// conformances' conditions, and its compile-time members, each of which
/// declares parameters of its own.
fn verify_struct(ctx: &Context, structure: StructDeclOp, types: &TrivialTypes) -> Held {
    let Some(generator) = structure.generator(ctx) else {
        return Err("its parameters are a `!kgen.generator`".to_string());
    };
    let scope = Scope::of(ctx, &generator);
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
            (None, Some(value)) => uses.expression(value),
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
    let scope = Scope::of(ctx, &generator);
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
            param.is_origin() != matches!(argument, PayloadTyArg::Origin(_))
        })
        .map(|position| {
            format!(
                "struct type `{name}` holds at position {position} an argument out of place for \
                 its parameter `{}`",
                params[position].pog.name
            )
        })
}

/// Whether the origin at `position` of `args`, one argument for each parameter
/// `generator` declares, is of the type `held` its parameter has at them.
fn origin_argument(
    ctx: &Context,
    generator: &GeneratorType,
    args: &[PayloadTyArg],
    (position, held): (usize, TypeHandle),
) -> Held {
    let declared = DeclaredParams::new(ctx, generator);
    let Some(param) =
        (declared.params().get(position)).filter(|_| declared.params().len() == args.len())
    else {
        return Ok(());
    };
    let Some(expected) = declared.origin_type(ctx, param, args) else {
        return Ok(());
    };
    if same_type(ctx, held, expected) {
        return Ok(());
    }
    Err(format!(
        "origin argument `{}` has type `{}`, not `{}`",
        param.pog.name,
        spelled(ctx, held),
        spelled(ctx, expected)
    ))
}

/// Whether each origin and each function among `args`, those a function symbol
/// of the type `signature` binds, is of the type its parameter has at them
/// ([`origin_argument`], [`function_argument`]).
fn typed_arguments(ctx: &Context, signature: TypeHandle, args: &[PayloadTyArg]) -> Held {
    let Some(generator) = dyn_cast::<GeneratorType>(ctx, signature) else {
        return Ok(());
    };
    (args.iter().enumerate()).try_for_each(|(position, argument)| match argument {
        PayloadTyArg::Origin(origin) => {
            origin_argument(ctx, &generator, args, (position, origin.ty(ctx)))
        }
        PayloadTyArg::Val(value) if function_symbol(ctx, *value).is_some() => {
            function_argument(ctx, &generator, args, (position, *value))
        }
        _ => Ok(()),
    })
}

/// Whether the function `value` at `position` of `args`, one argument for each
/// parameter `generator` declares, is of the type its parameter has at them.
fn function_argument(
    ctx: &Context,
    generator: &GeneratorType,
    args: &[PayloadTyArg],
    (position, value): (usize, ParamKey),
) -> Held {
    if generator.params.pogs.len() != args.len() {
        return Ok(());
    }
    ArgumentTypes::new(ctx, generator, args).function(ctx, (position, value))
}

/// Whether the function `value` is of the function type `expected`, whichever
/// declaration owns the parameters of a generic one.
fn function_fits(ctx: &Context, value: ParamKey, expected: TypeHandle) -> Held {
    let [held, declared] = [value.ty(ctx), expected].map(|ty| canonical_generic_callable(ctx, ty));
    if same_type(ctx, held, declared) {
        return Ok(());
    }
    fits(ctx, "value argument", value, &[expected])
}

/// Whether `value`, in a type's or an argument's `slot`, has one of the types
/// `accepted`.
fn fits(ctx: &Context, slot: &str, value: ParamKey, accepted: &[TypeHandle]) -> Held {
    let ty = value.ty(ctx);
    let fits = |expected: &TypeHandle| {
        same_kind(ctx, ty, *expected)
            || (is_trait_metatype(ctx, ty) && is_trait_metatype(ctx, *expected))
    };
    if accepted.iter().any(fits) {
        return Ok(());
    }
    Err(format!(
        "{slot} `{}` has type `{}`, not `{}`",
        spelled_param(ctx, value),
        spelled(ctx, ty),
        spelled(ctx, accepted[0])
    ))
}

/// An origin parameter of `generator` whose `_mlir_origin=` names a raw
/// origin the list does not declare raw, in words.
///
/// Upstream's `Origin[_mlir_origin=r]` requires `r` to be a
/// `_LitOriginTypeOfMut` parameter.
fn misnamed_raw_origin(generator: &GeneratorType) -> Option<String> {
    let declares_raw = |raw: &PayloadBinder| {
        (generator.decls.iter()).any(|decl| {
            matches!(decl, DeclExtra::Origin { owner, slot, lit: true, .. }
                if (owner, slot) == (&raw.owner, &raw.slot))
        })
    };
    let mut declared = generator.decls.iter().zip(&generator.params.pogs);
    declared.find_map(|(decl, pog)| match decl {
        DeclExtra::Origin {
            mlir_origin: OptionalBinder::Some(raw),
            ..
        } if !declares_raw(raw) => Some(format!(
            "origin parameter `{}` names raw origin `{}`, which its list does not declare raw",
            pog.name, raw.name
        )),
        _ => None,
    })
}

/// Whether a callable contract or a witness request spells a binder of `owner`
/// (`$contract`, `$synthetic:…`), which the construct holding it binds and
/// no declaration does. A `comptime for`'s binder is no such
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
    loops: HashMap<ParamId, TypeHandle>,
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
                let mut slots = scope.clone();
                for (binder, ty) in &self.loops {
                    slots.params.entry(binder.clone()).or_insert(*ty);
                }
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
        self.held(op, self.uses(scope).expression(start))?;
        let mut inner = scope.clone();
        inner.params.extend([loop_binder(ctx, looped)?]);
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
    /// which the call's own arguments bind. Each origin a function symbol binds
    /// is of its parameter's type.
    fn attribute(&self, op: Ptr<Operation>, part: &HeldPart, scope: &Scope) -> Result<()> {
        let callee = if matches!(part, HeldPart::ParamDecls(_)) {
            call_target(self.ctx, op)
                .map(|callee| function_scope(self.ctx, &callee, self.types))
                .transpose()?
        } else {
            None
        };
        self.held(op, self.part(part, callee.as_ref().unwrap_or(scope)))?;
        match (part, callee_symbol(self.ctx, op)) {
            (HeldPart::TypeArgs(arguments), Some(callee)) => {
                self.held(op, typed_arguments(self.ctx, callee.signature, arguments))
            }
            _ => Ok(()),
        }
    }

    /// The uses in `part`, an attribute under `scope`.
    fn part(&self, part: &HeldPart, scope: &Scope) -> Held {
        let ctx = self.ctx;
        let mut uses = self.uses(scope);
        match part {
            HeldPart::Symbol(_) => Ok(()),
            HeldPart::Constant(constant) => uses.constant(constant),
            HeldPart::Condition(value) | HeldPart::Index(value) | HeldPart::Expression(value) => {
                uses.expression(*value)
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
            HeldPart::Witness(witness) => uses.expression(witness.type_value),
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
        let Some(callee) = Callee::of(ctx, op)? else {
            return Ok(());
        };
        let callee_params = |callee: &str| removed.get(callee).map(Vec::as_slice);
        let body = Body {
            ctx,
            function: op,
            ops: nested_ops(ctx, op),
            callee: &callee,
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
    /// binder and no type.
    fn of_member(parameter: &PayloadAssociatedParameter) -> Self {
        let (PayloadAssociatedParameter::Type(binder)
        | PayloadAssociatedParameter::Value(binder)
        | PayloadAssociatedParameter::Origin(binder)) = parameter;
        Self {
            id: Some(binder_id(binder)),
            ty: None,
        }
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
            ConstraintPayload::WithMessage { condition, .. }
            | ConstraintPayload::Located {
                clause: condition, ..
            } => self.constraint(*condition),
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
            PayloadOperand::Value(value) => self.value(*value),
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
            (Some(value), _) => {
                self.value(value)?;
                match form {
                    Some(PayloadConstForm::FunctionInstance(OptionalType::Some(receiver))) => {
                        self.ty(*receiver)
                    }
                    _ => Ok(()),
                }
            }
            (None, ConstantAttr::Param(value)) => match form {
                Some(PayloadConstForm::NameList(ty)) => self.expression(value.retyped(ctx, *ty)),
                _ => self.expression(*value),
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
            let lane = named_types::dtype(ctx);
            return self.vector(&vector, &[lane], &[named_types::simd_length(ctx)]);
        }
        // The storage may hold the raw attribute of either slot, as
        // upstream's `!pop.simd` does.
        if let Some(storage) = dyn_cast::<SimdType>(ctx, ty) {
            let widths = [named_types::simd_length(ctx), IndexType::get(ctx).into()];
            let widths = match storage.dtype {
                SimdDtypeSlot::Address => &widths[..1],
                _ => &widths[..],
            };
            let lanes = [named_types::dtype(ctx), DTypeType::get(ctx).into()];
            return self.vector(&storage, &lanes, widths);
        }
        if let Some(origin) = dyn_cast::<OriginType>(ctx, ty) {
            return match &origin.0 {
                OriginMutSlot::Known(_) => Ok(()),
                OriginMutSlot::Expr(mutability) => {
                    let accepted = named_types::bool(ctx);
                    self.slot("mutability", *mutability, &[accepted])
                }
            };
        }
        if let Some(pointer) = pointer_struct(ctx, ty)
            && let Some(reference) = pointer.reference(ctx)
        {
            self.origin(reference.origin)?;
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
            self.origin(reference.origin)?;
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
        let pack = dyn_cast::<RefPackType>(ctx, ty);
        if let Some(pack) = &pack {
            self.origin(pack.origin)?;
        }
        let pack = pack.map(|pack| pack.elements.clone());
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
        if let PayloadEnvironment::Capturing(captures) = &function.metadata.origins.environment {
            for capture in captures {
                self.origin(capture.origin)?;
            }
        }
        for pog in &function.args.pogs {
            if let PogDefault::Declared { arguments, .. } = &pog.default {
                self.arguments(None, arguments)?;
            }
        }
        signature_types(self.ctx, function)
            .into_iter()
            .try_for_each(|ty| self.ty(ty))
    }

    /// The uses in `origin`: each origin parameter it names, declared around
    /// it, each expression a projection holds, and the type of a root or a cast.
    fn origin(&mut self, origin: ParamKey) -> Held {
        let ctx = self.ctx;
        verify_attr(&*origin.attribute(ctx), ctx)
            .map_err(|error| format!("`{}`: {error}", spelled_param(ctx, origin)))?;
        if origin.is_origin_root(ctx) || origin.isa::<OriginMutCastAttr>(ctx) {
            self.ty(origin.ty(ctx))?;
        }
        if let Some(binder) = named_parameter(ctx, origin) {
            let declared = self.declared(binder)?.map(|ty| origin_type(ctx, ty));
            return self.agrees(binder, origin.ty(ctx), declared);
        }
        (origin.operands(ctx).into_iter()).try_for_each(|part| self.expression(part))
    }

    /// A pointer's or a reference's address space, and the `element` it
    /// points to.
    fn pointee(&mut self, element: TypeHandle, address_space: &PayloadAddressSpace) -> Held {
        if let Some(space) = space_expr(address_space) {
            let accepted = named_types::address_space(self.ctx);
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
        let typed = |argument: &PayloadTyArg| {
            matches!(argument, PayloadTyArg::Val(value)
                if !value.is_constant(ctx) || function_symbol(ctx, *value).is_some())
        };
        let types = declared
            .filter(|_| !args.iter().any(|argument| spread(argument).is_some()))
            .filter(|_| args.iter().any(typed))
            .map(|declared| ArgumentTypes::new(ctx, declared, args));
        for (position, argument) in args.iter().enumerate() {
            if let Some(list) = spread(argument) {
                self.slot("spread list", list, &[type_list_type(ctx)])?;
                continue;
            }
            match argument {
                PayloadTyArg::Ty(ty) => self.ty(*ty)?,
                PayloadTyArg::Origin(origin) => {
                    self.origin(*origin)?;
                    if let Some(declared) = declared {
                        origin_argument(ctx, declared, args, (position, origin.ty(ctx)))?;
                    }
                }
                PayloadTyArg::Val(value) if function_symbol(ctx, *value).is_some() => {
                    self.value(*value)?;
                    if let Some(types) = &types {
                        types.function(ctx, (position, *value))?;
                    }
                }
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
        match (value.is_constant(self.ctx), expected) {
            (true, _) => self.value(value),
            (false, _) if let Some(ty) = open_type(self.ctx, value) => self.ty(ty),
            (false, Some(expected)) => self.slot("value argument", value, &[expected]),
            (false, None) => self.expression(value),
        }
    }

    /// The uses in a constant: a type, an address's type, a function's type and
    /// arguments, and those in the parts of an aggregate, a struct's fields
    /// among them.
    fn value(&mut self, value: ParamKey) -> Held {
        let ctx = self.ctx;
        match value.value(ctx) {
            Some(PayloadValue::Type(ty)) => self.ty(*ty),
            Some(PayloadValue::Pointer { .. } | PayloadValue::StoreToMem(_)) => {
                self.ty(value.ty(ctx))
            }
            Some(PayloadValue::FuncSymbol { symbol, arguments }) => {
                self.ty(value.ty(ctx))?;
                self.function_symbol(symbol, arguments)
            }
            Some(_) => Ok(()),
            None => {
                if let Some(held) = value.as_struct(ctx) {
                    self.struct_value(held)?;
                }
                (value.parts(ctx).into_iter()).try_for_each(|part| self.value(part))
            }
        }
    }

    /// The arguments the constant function `symbol` binds, each origin of the
    /// type its parameter has at them.
    fn function_symbol(&mut self, symbol: &str, arguments: &[PayloadTyArg]) -> Held {
        let ctx = self.ctx;
        self.arguments(None, arguments)?;
        let callee =
            (self.types.module().callee(ctx, symbol)).map_err(|error| error.to_string())?;
        callee.map_or(Ok(()), |callee| {
            typed_arguments(ctx, callee.signature, arguments)
        })
    }

    /// An expression standing for a type. A trait is one too, whose own type
    /// is its metatype: `Trait` of `TypeList[Trait: type_of(AnyType), …]`.
    fn type_expression(&mut self, value: ParamKey) -> Held {
        let ctx = self.ctx;
        if is_trait_metatype(ctx, value.ty(ctx)) {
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
        fits(self.ctx, slot, value, accepted)?;
        self.expression(value)
    }

    /// The uses in `value` and in the expressions and types it holds.
    fn expression(&mut self, value: ParamKey) -> Held {
        let ctx = self.ctx;
        if value.is_origin(ctx) {
            return self.origin(value);
        }
        verify_attr(&*value.attribute(ctx), ctx)
            .map_err(|error| format!("`{}`: {error}", spelled_param(ctx, value)))?;
        let ty = value.ty(ctx);
        match value.node(ctx) {
            None if let Some(held) = value.dyn_cast::<ParamListTabulateAttr>(ctx) => {
                self.expression(held.count)?;
                let index = Slot {
                    id: None,
                    ty: Some(named_types::int(ctx)),
                };
                return self.signature(vec![index], |uses| uses.expression(held.element));
            }
            None if let Some(binder) = value.decl_ref(ctx) => self.reference(binder, Some(ty))?,
            None if let Some(read) = value.dyn_cast::<ParamIndexRefAttr>(ctx) => {
                self.index_reference((read.depth, read.index), ty)?;
            }
            None if value.isa::<HoleAttr>(ctx) => {
                return Err(format!(
                    "`{}` holds an unbound hole",
                    spelled_param(ctx, value)
                ));
            }
            None if value.isa::<UnknownAttr>(ctx) => {
                return Err(format!(
                    "`{}` holds an unsolved parameter",
                    spelled_param(ctx, value)
                ));
            }
            // A list of values is the sequence of a local display binding,
            // which an element or a length query reads.
            None if value.application(ctx).is_some() && !is_value_or_values(ctx, ty) => {
                return Err(format!(
                    "`{}` applies to a `{}` result, not a value",
                    spelled_param(ctx, value),
                    spelled(ctx, ty)
                ));
            }
            _ if value.origin(ctx).is_some() => {
                self.ty(ty)?;
            }
            _ if let Some(ty) = as_type(ctx, value) => self.ty(ty)?,
            None if let Some(held) = value.dyn_cast::<LITStructAttr>(ctx) => {
                self.struct_value(held)?;
            }
            None if let Some(read) = value.dyn_cast::<StructExtractAttr>(ctx) => {
                self.struct_field(read)?;
            }
            None if let Some(witness) = value.dyn_cast::<GetWitnessAttr>(ctx) => {
                self.type_member(witness)?;
            }
            None => {
                canonical_operation(ctx, value)?;
                if let Some(given) = value.given_type(ctx) {
                    self.ty(given)?;
                }
            }
            _ => {}
        }
        (value.operands(ctx).into_iter()).try_for_each(|operand| self.expression(operand))
    }

    /// The type's member `witness` as a use of the trait it names. Upstream
    /// checks no use of one. Whether the trait declares the member is not
    /// asked, since a `lit.trait_decl` holds its methods alone (R759).
    fn type_member(&self, witness: &GetWitnessAttr) -> Held {
        let name = &witness.trait_symbol;
        match self.types.module().lookup_trait(name) {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err(format!(
                "trait `{name}` of the member `{}` is not declared",
                witness.witness_name
            )),
            Err(error) => Err(error.disp(self.ctx).to_string()),
        }
    }

    /// The struct value `held` as a use of its struct's declaration, upstream's
    /// `LITStructAttr::verifySymbolUses`: it has the fields declared, in order,
    /// each of the type declared.
    fn struct_value(&self, held: &LITStructAttr) -> Held {
        let ctx = self.ctx;
        let Some((symbol, declared)) = self.declared_fields(held.ty)? else {
            return Ok(());
        };
        if declared.len() != held.fields.len() {
            return Err(format!(
                "a value of struct `{symbol}` has {} fields where it declares {}",
                held.fields.len(),
                declared.len()
            ));
        }
        for ((name, ty), field) in declared.iter().zip(&held.fields) {
            if *name != field.name {
                return Err(format!(
                    "a value of struct `{symbol}` has the field `{}` where it declares `{name}`",
                    field.name
                ));
            }
            let found = field.value.ty(ctx);
            if !same_kind(ctx, found, *ty) {
                return Err(field_mismatch(ctx, (&symbol, name), found, *ty));
            }
        }
        Ok(())
    }

    /// The field read `read` as a use of its struct's declaration: the field is
    /// declared, of the type the read has.
    fn struct_field(&self, read: &StructExtractAttr) -> Held {
        let ctx = self.ctx;
        let Some((symbol, declared)) = self.declared_fields(read.struct_value.ty(ctx))? else {
            return Ok(());
        };
        let Some((name, ty)) = declared.iter().find(|(name, _)| *name == read.field) else {
            return Err(format!(
                "struct `{symbol}` declares no field `{}`",
                read.field
            ));
        };
        if !same_kind(ctx, read.ty, *ty) {
            return Err(field_mismatch(ctx, (&symbol, name), read.ty, *ty));
        }
        Ok(())
    }

    /// The symbol of the struct type `ty` and its declared fields, their types
    /// at its arguments. `None` for any other type.
    fn declared_fields(&self, ty: TypeHandle) -> DeclaredFields {
        let ctx = self.ctx;
        let Some(held) = dyn_cast::<StructType>(ctx, ty) else {
            return Ok(None);
        };
        let symbol = held.symbol.clone();
        let declared = (self.types.module().lookup_struct(struct_template(&symbol)))
            .and_then(|declared| Some((declared.fields(ctx), declared.generator(ctx)?)));
        let Some((fields, generator)) = declared else {
            return Err(format!("struct `{symbol}` of a value is not declared"));
        };
        let types = ArgumentTypes::new(ctx, &generator, &held.args);
        let fields = (fields.into_iter())
            .map(|(name, ty)| (name, types.evaluator.rebound_type(ctx, ty).unwrap_or(ty)))
            .collect();
        Ok(Some((symbol, fields)))
    }

    /// The use of `binder`, at the type `used` when the use spells one.
    fn reference(&self, binder: &PayloadBinder, used: Option<TypeHandle>) -> Held {
        let declared = self.declared(binder)?;
        used.map_or(Ok(()), |used| self.agrees(binder, used, declared))
    }

    /// The type `binder` is declared with around its use; `None` for a
    /// contract's, and for a slot that declares none.
    fn declared(&self, binder: &PayloadBinder) -> std::result::Result<Option<TypeHandle>, String> {
        if is_contract_binder(&binder.owner) {
            return Ok(None);
        }
        let id = binder_id(binder);
        let inner = self
            .signatures
            .iter()
            .rev()
            .flatten()
            .find(|slot| slot.id.as_ref() == Some(&id));
        match inner {
            Some(slot) => Ok(slot.ty),
            None => (self.scope.params.get(&id).copied().map(Some)).ok_or_else(|| {
                format!(
                    "invalid use of parameter with no declaration `{}` of `{}`",
                    binder.name, binder.owner
                )
            }),
        }
    }

    /// Whether the use of `binder` at the type `used` is of its `declared`
    /// one.
    fn agrees(
        &self,
        binder: &PayloadBinder,
        used: TypeHandle,
        declared: Option<TypeHandle>,
    ) -> Held {
        let ctx = self.ctx;
        let Some(declared) = declared else {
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

/// The `!lit.origin<m>` an origin parameter declared `ty` names as an origin:
/// that of the origin an `Origin[mut=m]` holds.
fn origin_type(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    let held = dyn_cast::<StructType>(ctx, ty).and_then(|held| {
        (held.args.iter()).find_map(|argument| match argument {
            PayloadTyArg::Origin(origin) => Some(origin.ty(ctx)),
            _ => None,
        })
    });
    held.unwrap_or(ty)
}

/// A struct's symbol with its fields and their types, or why there are none.
type DeclaredFields = std::result::Result<Option<(String, Vec<(String, TypeHandle)>)>, String>;

/// That the field `name` of the struct `symbol` is used at the type `found`,
/// where it is declared of the type `declared`, in words.
fn field_mismatch(
    ctx: &Context,
    (symbol, name): (&str, &str),
    found: TypeHandle,
    declared: TypeHandle,
) -> String {
    format!(
        "field `{name}` of struct `{symbol}` has type `{}`, not `{}`",
        spelled(ctx, found),
        spelled(ctx, declared)
    )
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
        let mut evaluator = declared.origin_bindings(args);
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

    /// Whether the function `value` is of the type of the parameter at
    /// `position`.
    ///
    /// The type may name a parameter the list does not declare, which the
    /// arguments do not bind: a method's struct's, or that of the body whose
    /// function an inflated struct's callee is.
    fn function(&self, ctx: &Context, (position, value): (usize, ParamKey)) -> Held {
        let params = self.declared.params();
        let binds = |ty| {
            (named_in(ctx, &PayloadTyArg::Ty(ty)).iter())
                .all(|id| params.iter().any(|param| param.has_id(id)))
        };
        let bound = params.get(position).is_some_and(|param| binds(param.input));
        self.at(ctx, position)
            .filter(|_| bound)
            .map_or(Ok(()), |expected| function_fits(ctx, value, expected))
    }
}
