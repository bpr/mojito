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

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;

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

use mojito_checked::declaration::{
    AssociatedParameter, FunctionDeclaration, StructDeclaration, TraitDeclaration,
};
use mojito_symbol::symbol::is_inflated_function_name;
use mojito_types::ct::CtValue;
use mojito_types::param_expr::{MetaTy, ParamExpr, ParamId, ParamKind, ParamRef};
use mojito_types::types::{
    AddressSpaceSlot, ArraySize, ConstraintOperand, DependentType, FuncTy, GenericConstraint,
    LitOriginMut, ParamDecl, SimdDtype, SimdWidth, Ty, TyArg, TyKind, address_space_ty,
    binds_pack_elementwise, list_spread, simd_length_ty,
};

use crate::attr_type_walker::{AttrPart, attribute_parts};
use crate::export::{body_removals, export_declarations, export_function_declaration, param_id};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::ComptimeForOp;
use crate::kgen::call::verify_symbol_uses;
use crate::kgen::declared_params::DeclaredParams;
use crate::kgen::func::export_generator;
use crate::kgen::module::{struct_decls, trait_decls};
use crate::kgen::ops::{GeneratorOp, Signature};
use crate::kgen::param::{export_meta, export_param};
use crate::kgen::parameter_evaluator::ParameterEvaluator;
use crate::kgen::pog::DeclExtra;
use crate::kgen::types::GeneratorType;
use crate::lit::structs::export_struct;
use crate::lit::traits::export_trait;
use crate::lit::var::VarDeclOp;
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr};
use crate::parameter_rules::method_struct;
use crate::pop::memory::StackAllocationOp;
use crate::rewriter::{nested_ops, region_blocks};
use crate::transforms::callee_reads::call_target;
use crate::transforms::callees::Callees;
use crate::transforms::forward_view::Body;
use crate::transforms::trivial_types::TrivialTypes;
use crate::transforms::unused_arguments::identify_unused_arguments;
use crate::transforms::unused_parameters::ReducedBody;
use crate::types::{ExportContext, import_ty_args};
use crate::value::Const;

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
/// a declaration or an attribute part that does not export.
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
            let structure = export_struct(ctx, types.params(), structure)?;
            declaration(&name, verify_struct(ctx, &structure, types))?;
        }
    }
    for (name, declared) in trait_decls(ctx, module)? {
        let declared = export_trait(ctx, types.params(), declared)?;
        declaration(&name, verify_trait(ctx, &declared, types))?;
    }
    let callees = &Callees::of(types.module());
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if !Operation::is_op::<GeneratorOp>(op, ctx) {
            continue;
        }
        let signature = Signature::of(ctx, op)?;
        let declaration = export_function_declaration(ctx, types.params(), op, &signature)?;
        GeneratorVerifier {
            ctx,
            symbol: &signature.symbol,
            types,
            callees,
            loops: nested_ops(ctx, op)
                .into_iter()
                .filter_map(|op| Operation::get_op::<ComptimeForOp>(op, ctx))
                .map(|looped| loop_binder(ctx, types.params(), looped))
                .collect::<Result<_>>()?,
        }
        .generator(op, declaration.as_ref())?;
    }
    verify_symbol_uses(ctx, module, &|_| None)
}

/// Whether the uses read so far hold: the first that does not, in words.
type Held = std::result::Result<(), String>;

/// The parameters declared around a body or a declaration, each with the
/// type it is declared with.
type Scope = HashMap<ParamId, MetaTy>;

/// The parameters each use in the function `name` may name: its own and
/// its regions', each declaration's it is nested in, and those of the
/// struct whose method the outermost one is.
fn function_scope(ctx: &Context, name: &str, types: &TrivialTypes) -> Result<Scope> {
    let mut scope = Scope::new();
    let mut link = types.module().declaration(ctx, name)?;
    while let Some(declaration) = link {
        scope.extend(binders(
            declaration
                .param_decls
                .iter()
                .chain(&declaration.region_binders),
        ));
        link = declaration
            .enclosing
            .as_deref()
            .map(|enclosing| types.module().declaration(ctx, enclosing))
            .transpose()?
            .flatten();
    }
    if let Some((_, params)) = method_struct(ctx, name, types.module())? {
        scope.extend(binders(&export_generator(ctx, types.params(), &params)?));
    }
    Ok(scope)
}

/// Each of `decls` by its identity, with the type it is declared with.
fn binders<'d>(
    decls: impl IntoIterator<Item = &'d ParamDecl>,
) -> impl Iterator<Item = (ParamId, MetaTy)> {
    decls
        .into_iter()
        .map(|decl| (decl.id().clone(), decl.binder_meta()))
}

/// The uses in `structure`'s declaration: in its parameters, its fields, its
/// conformances' conditions, and its compile-time members, each of which
/// declares parameters of its own.
fn verify_struct(ctx: &Context, structure: &StructDeclaration, types: &TrivialTypes) -> Held {
    let scope: Scope = binders(&structure.param_decls).collect();
    let uses = &mut ParameterCollector::new(ctx, &scope, types);
    uses.param_decls(&structure.param_decls, |_| Ok(()))
        .map_err(within("its parameters"))?;
    for (name, ty) in &structure.fields {
        uses.ty(ty).map_err(within(format!("field `{name}`")))?;
    }
    for conformance in structure.conformances.iter().chain(&structure.declared) {
        let role = || format!("its conformance to `{}`", conformance.trait_name);
        uses.constraints(&conformance.conditions)
            .map_err(within(role()))?;
    }
    let member = |name: &str| within(format!("member `{name}`"));
    for (name, ty) in &structure.associated_types {
        uses.ty(ty).map_err(member(name))?;
    }
    for (name, value) in &structure.associated_values {
        uses.expression(value).map_err(member(name))?;
    }
    for declared in &structure.parameterized_associated_types {
        let params = declared.params.iter().map(Slot::of_member).collect();
        uses.signature(params, |uses| uses.ty(&declared.template))
            .map_err(member(&declared.name))?;
    }
    for declared in &structure.parameterized_associated_values {
        uses.param_decls(&declared.params, |uses| uses.expression(&declared.body))
            .map_err(member(&declared.name))?;
    }
    Ok(())
}

/// The uses in `declared`'s declaration: in its parameters, and in each
/// requirement's signature, under the requirement's own parameters.
fn verify_trait(ctx: &Context, declared: &TraitDeclaration, types: &TrivialTypes) -> Held {
    let scope: Scope = binders(&declared.param_decls).collect();
    let uses = &mut ParameterCollector::new(ctx, &scope, types);
    uses.param_decls(&declared.param_decls, |_| Ok(()))
        .map_err(within("its parameters"))?;
    for requirement in &declared.requirements {
        let mut types = requirement
            .param_types
            .iter()
            .chain([&requirement.return_type])
            .chain(&requirement.variadic)
            .chain(&requirement.kw_variadic);
        uses.param_decls(&requirement.param_decls, |uses| {
            types.try_for_each(|ty| uses.ty(ty))
        })
        .map_err(within(format!("requirement `{}`", requirement.name)))?;
    }
    Ok(())
}

/// A finding made in `role`, in words.
fn within(role: impl Into<String>) -> impl FnOnce(String) -> String {
    let role = role.into();
    move |finding| format!("{role}: {finding}")
}

/// Why `args`, the arguments of an instance of the struct `name` declaring
/// `binders`, are not one per declared parameter, each origin at an origin
/// parameter's position; `None` when they are.
///
/// A struct that spells its pack element by element
/// ([`binds_pack_elementwise`]) holds as many arguments as the pack does
/// elements, where upstream holds the pack's one list.
fn misplaced_argument(name: &str, binders: &[ParamDecl], args: &[TyArg]) -> Option<String> {
    let counted = args.len() == binders.len()
        || (binds_pack_elementwise(name)
            && (!args.is_empty() || ParamDecl::sole_type_pack(binders).is_some()));
    if !counted {
        return Some(format!(
            "struct type `{name}` holds {} arguments where `{name}` declares {} parameters",
            args.len(),
            binders.len()
        ));
    }
    binders
        .iter()
        .zip(args)
        .position(|(decl, argument)| decl.is_origin() != argument.is_origin())
        .map(|position| {
            format!(
                "struct type `{name}` holds at position {position} an argument out of place for \
                 its parameter `{}`",
                binders[position].name()
            )
        })
}

/// An origin parameter of `decls` whose `_mlir_origin=` names a raw origin
/// the list does not declare raw, in words.
///
/// Upstream's `Origin[_mlir_origin=r]` requires `r` to be a
/// `_LitOriginTypeOfMut` parameter.
fn misnamed_raw_origin(decls: &[ParamDecl]) -> Option<String> {
    let declares_raw = |raw| {
        decls.iter().any(
            |decl| matches!(decl, ParamDecl::Origin { origin, lit: true, .. } if origin == raw),
        )
    };
    decls.iter().find_map(|decl| match decl {
        ParamDecl::Origin {
            name,
            mlir_origin: Some(raw),
            ..
        } if !declares_raw(raw) => Some(format!(
            "origin parameter `{name}` names raw origin #{}, which its list does not declare raw",
            raw.0
        )),
        _ => None,
    })
}

/// Whether a callable contract or a witness request spells the binder `id`
/// (`$contract`, `$callable:…`, `$synthetic:…`), which the construct holding
/// it binds and no declaration does. A `comptime for`'s binder is no such
/// one: its loop declares it.
fn is_contract_binder(id: &ParamId) -> bool {
    id.owner.starts_with('$') && !id.is_comptime_for_binder()
}

/// The binder `looped` declares, with the type its sequence gives it.
fn loop_binder(
    ctx: &Context,
    params: &ExportContext,
    looped: ComptimeForOp,
) -> Result<(ParamId, MetaTy)> {
    let decl = looped.sequence(ctx)?.param_decl;
    Ok((decl.reference()?.id, export_meta(ctx, params, decl.ty)?))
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
    symbol: &'a str,
    types: &'a TrivialTypes,
    callees: &'a Callees,
    /// The binder of each `hlcf.comptime_for` of the body, by which a slot's
    /// type may name one ([`is_slot`]).
    loops: Scope,
}

impl GeneratorVerifier<'_> {
    /// Verify the generator `op`: its signature, its body, and its recorded
    /// removals.
    fn generator(
        &self,
        op: Ptr<Operation>,
        declaration: Option<&FunctionDeclaration>,
    ) -> Result<()> {
        let scope = function_scope(self.ctx, self.symbol, self.types)?;
        if let Some(declaration) = declaration {
            self.held(op, self.uses(&scope).function_signature(declaration))?;
        }
        self.regions(op, &scope, &mut HashSet::new())?;
        declaration.map_or(Ok(()), |declaration| self.removals(op, declaration))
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
        let params = self.types.params();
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
            for part in attribute_parts(ctx, params, op)? {
                self.attribute(op, &part, scope)?;
            }
            return self.regions(op, scope, seen);
        };
        let start = export_param(ctx, params, &looped.sequence(ctx)?.initial)?;
        self.held(op, self.uses(scope).expression(&start))?;
        let mut inner = scope.clone();
        inner.extend([loop_binder(ctx, params, looped)?]);
        for part in attribute_parts(ctx, params, op)? {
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
        let ty = self.types.export(self.ctx, ty)?;
        self.held(op, self.uses(scope).ty(&ty))
    }

    /// Verify `part`, one of the attributes of `op`.
    ///
    /// A call's contract restates its callee's parameters as the callee
    /// declares them, so their types name the callee's and its struct's,
    /// which the call's own arguments bind.
    fn attribute(&self, op: Ptr<Operation>, part: &AttrPart, scope: &Scope) -> Result<()> {
        let callee = if matches!(part, AttrPart::ParamDecls(_)) {
            call_target(self.ctx, op)
                .map(|callee| function_scope(self.ctx, &callee, self.types))
                .transpose()?
        } else {
            None
        };
        self.held(op, self.part(part, callee.as_ref().unwrap_or(scope)))
    }

    /// The uses in `part`, an attribute under `scope`.
    fn part(&self, part: &AttrPart, scope: &Scope) -> Held {
        let mut uses = self.uses(scope);
        match part {
            AttrPart::Symbol(_) => Ok(()),
            AttrPart::Constant(constant) => match constant {
                Const::Param(value) => uses.expression(value),
                Const::Value(value) => uses.value(value),
                Const::FunctionInstance {
                    arguments,
                    receiver,
                    ..
                } => {
                    uses.arguments(None, arguments)?;
                    receiver.iter().try_for_each(|ty| uses.ty(ty))
                }
                _ => Ok(()),
            },
            AttrPart::Index(value) | AttrPart::Expression(value) => uses.expression(value),
            AttrPart::Binder(binder) => uses.reference(binder, None),
            AttrPart::Type(ty) => uses.ty(ty),
            AttrPart::TypeArgs(arguments) => uses.arguments(None, arguments),
            AttrPart::ParamArgs(arguments) => arguments
                .iter()
                .filter_map(|argument| argument.expr.as_ref())
                .try_for_each(|value| uses.expression(value)),
            AttrPart::ParamDecls(decls) => uses.param_decls(decls, |_| Ok(())),
            AttrPart::Witness(witness) => uses.ty(&witness.ty),
        }
    }

    /// Verify that the body of the generator `op`, declared by
    /// `declaration`, reads no argument and no compile-time parameter its
    /// `mojito.body` records as removed, given the removals of its callees
    /// recorded beside them.
    fn removals(&self, op: Ptr<Operation>, declaration: &FunctionDeclaration) -> Result<()> {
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
        let callee_params = |callee: &str| removed.get(callee).map(Vec::as_slice);
        let body = Body {
            ctx,
            function: op,
            ops: nested_ops(ctx, op),
            symbol: self.symbol,
            declaration,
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
                self.symbol,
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
    ty: Option<MetaTy>,
}

impl Slot {
    /// The parameter `decl` declares.
    fn of(decl: &ParamDecl) -> Self {
        Self {
            id: Some(decl.id().clone()),
            ty: Some(decl.binder_meta()),
        }
    }

    /// A parameterized associated type's parameter, whose record holds its
    /// binder and no type, and no binder either for an origin.
    fn of_member(parameter: &AssociatedParameter) -> Self {
        let id = match parameter {
            AssociatedParameter::Type(binder) | AssociatedParameter::Value(binder) => {
                Some(binder.id.clone())
            }
            AssociatedParameter::Origin(_) => None,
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

    /// The signature `declaration` gives its function.
    fn function_signature(&mut self, declaration: &FunctionDeclaration) -> Held {
        self.param_decls(&declaration.param_decls, |_| Ok(()))?;
        declaration
            .param_types
            .iter()
            .chain(&declaration.variadic)
            .chain(&declaration.kw_variadic)
            .chain([&declaration.ret_ty])
            .chain(&declaration.error_ty)
            .try_for_each(|ty| self.ty(ty))
    }

    /// Run `walk` inside a signature of `parameters`.
    fn signature(&mut self, parameters: Vec<Slot>, walk: impl FnOnce(&mut Self) -> Held) -> Held {
        self.signatures.push(parameters);
        let held = walk(self);
        self.signatures.pop();
        held
    }

    /// The declarations of `decls`, each under all of them, then `walk`
    /// inside the signature they make.
    fn param_decls(&mut self, decls: &[ParamDecl], walk: impl FnOnce(&mut Self) -> Held) -> Held {
        if let Some(finding) = misnamed_raw_origin(decls) {
            return Err(finding);
        }
        self.signature(decls.iter().map(Slot::of).collect(), |uses| {
            for decl in decls {
                match decl {
                    ParamDecl::Type {
                        callable_bound,
                        default,
                        ..
                    } => callable_bound
                        .iter()
                        .chain(default)
                        .try_for_each(|ty| uses.ty(ty))?,
                    ParamDecl::Value { ty, default, .. } => {
                        uses.ty(ty)?;
                        default
                            .iter()
                            .try_for_each(|value| uses.expression(value))?;
                    }
                    ParamDecl::Origin { .. } => {}
                }
                uses.constraints(decl.constraints())?;
            }
            walk(uses)
        })
    }

    /// The operands of a `where` clause's or a conformance's `constraints`.
    fn constraints(&mut self, constraints: &[GenericConstraint]) -> Held {
        let operands = RefCell::new(Vec::new());
        for constraint in constraints {
            let Ok(_) = constraint.try_map(&|operand| {
                operands.borrow_mut().push(operand.clone());
                Ok::<_, Infallible>(operand.clone())
            });
        }
        operands
            .into_inner()
            .iter()
            .try_for_each(|operand| self.operand(operand))
    }

    fn operand(&mut self, operand: &ConstraintOperand) -> Held {
        match operand {
            ConstraintOperand::Param(binder) => self.reference(binder, None),
            ConstraintOperand::Value(value) => self.value(value),
            ConstraintOperand::Type(ty) => self.ty(ty),
            ConstraintOperand::PackLength(list) | ConstraintOperand::Values(list) => {
                self.operand(list)
            }
            ConstraintOperand::Expr(value) => self.expression(value),
        }
    }

    fn ty(&mut self, ty: &Ty) -> Held {
        match ty.kind() {
            TyKind::Param {
                binder,
                callable_bound,
                ..
            } => {
                self.reference(binder, Some(&MetaTy::Type))?;
                callable_bound.iter().try_for_each(|bound| self.ty(bound))
            }
            TyKind::Assoc { base, args, .. } => {
                self.ty(base)?;
                self.arguments(None, args)
            }
            TyKind::Dependent(DependentType::Parameter(value)) => self.type_expression(value),
            TyKind::Struct(..) if let Some((dtype, width)) = ty.kind().as_simd() => {
                let lane = [MetaTy::value(Ty::dtype())];
                self.vector((&dtype, &lane), (&width, &[length()]))
            }
            // The storage may hold the raw attribute of either slot, as
            // upstream's `!pop.simd` does.
            TyKind::KgenSimd { dtype, width } => {
                let lanes = [Ty::dtype(), Ty::kgen_dtype()].map(MetaTy::value);
                self.vector(
                    (dtype, &lanes),
                    (width, &[length(), MetaTy::value(Ty::index())]),
                )
            }
            TyKind::KgenAddressSimd {
                width: SimdWidth::Expr(width),
            } => self.slot("width", width, &[length()]),
            TyKind::LitOrigin(LitOriginMut::Expr(mutability)) => {
                self.slot("mutability", mutability, &[MetaTy::bool()])
            }
            TyKind::Struct(..) if let Some(reference) = ty.kind().pointer_lit_ref() => {
                self.pointee(&reference.referent, &reference.address_space)
            }
            TyKind::Struct(name, args) => {
                let Some(structure) = self.types.module().lookup_struct(name) else {
                    return Err(format!(
                        "struct type `{name}` names no struct the module or a package it links \
                         declares"
                    ));
                };
                let binders = &structure
                    .param_decls(self.ctx, self.types.params())
                    .map_err(|error| error.disp(self.ctx).to_string())?;
                misplaced_argument(name, binders, args).map_or(Ok(()), Err)?;
                self.arguments(structure.generator(self.ctx).as_ref(), args)
            }
            TyKind::GenericFunc(generic) => {
                self.param_decls(&generic.decls, |uses| uses.function_ty(&generic.func))
            }
            TyKind::Generator(generator) => {
                self.param_decls(&generator.params, |uses| uses.ty(&generator.result))
            }
            TyKind::Func(function) => self.function_ty(function),
            // A literal struct or a reference pack spreads a list computed
            // from packs still open, as `VariadicPack._kgen_pack_with_pointer_type` does.
            TyKind::Tuple(types)
            | TyKind::LitRefPack {
                elements: types, ..
            } if let [spread] = types.as_slice()
                && let Some(list) = list_spread(spread) =>
            {
                self.slot("spread list", list, &[MetaTy::type_list()])
            }
            TyKind::Overload(types)
            | TyKind::Tuple(types)
            | TyKind::RuntimePack(types)
            | TyKind::Variant(types)
            | TyKind::LitRefPack {
                elements: types, ..
            } => types.iter().try_for_each(|ty| self.ty(ty)),
            TyKind::ComptimeList(element)
            | TyKind::ParamList(element)
            | TyKind::VariadicPack(element)
            | TyKind::AnyStruct(element) => self.ty(element),
            TyKind::KgenPointer {
                element,
                address_space,
            } => self.pointee(element, address_space),
            TyKind::Ref(reference) => self.pointee(&reference.referent, &reference.address_space),
            TyKind::PopArray { size, element } => {
                if let ArraySize::Expr(size) = size {
                    self.slot("array size", size, &[MetaTy::value(Ty::index())])?;
                }
                self.ty(element)
            }
            TyKind::KgenAddressSimd { .. }
            | TyKind::LitOrigin(_)
            | TyKind::LitOriginSet
            | TyKind::None
            | TyKind::Never
            | TyKind::Infer
            | TyKind::AnyTrait(_)
            | TyKind::Trait(_)
            | TyKind::TypeType
            | TyKind::KgenString
            | TyKind::PopIntLiteral
            | TyKind::PopFloatLiteral
            | TyKind::KgenDeferred
            | TyKind::KgenTarget
            | TyKind::Index
            | TyKind::I1
            | TyKind::Ui8
            | TyKind::KgenDtype
            | TyKind::SelfType => Ok(()),
        }
    }

    fn function_ty(&mut self, function: &FuncTy) -> Held {
        function
            .params
            .iter()
            .chain([&function.ret])
            .chain(function.variadic.iter())
            .chain(function.kw_variadic.iter())
            .chain(function.error.iter())
            .try_for_each(|ty| self.ty(ty))
    }

    /// A pointer's or a reference's address space, and the `element` it
    /// points to.
    fn pointee(&mut self, element: &Ty, address_space: &AddressSpaceSlot) -> Held {
        if let Some(space) = address_space.expr() {
            self.slot("address space", space, &[MetaTy::value(address_space_ty())])?;
        }
        self.ty(element)
    }

    /// A vector's symbolic lane and width, each of one of the types beside
    /// it.
    fn vector(
        &mut self,
        (dtype, lanes): (&SimdDtype, &[MetaTy]),
        (width, widths): (&SimdWidth, &[MetaTy]),
    ) -> Held {
        if let SimdDtype::Expr(dtype) = dtype {
            self.slot("lane", dtype, lanes)?;
        }
        if let SimdWidth::Expr(width) = width {
            self.slot("width", width, widths)?;
        }
        Ok(())
    }

    /// The arguments `args` bind, to the parameters `declared` lists when the
    /// struct holding them declares some.
    ///
    /// A list computed from packs still open stands for every argument its
    /// pack binds, so the ones beside it are at no position of the list.
    fn arguments(&mut self, declared: Option<&GeneratorType>, args: &[TyArg]) -> Held {
        let spread = |argument: &TyArg| match argument {
            TyArg::Ty(ty) => list_spread(ty).cloned(),
            _ => None,
        };
        let types = declared
            .filter(|_| !args.iter().any(|argument| spread(argument).is_some()))
            .filter(|_| args.iter().any(|argument| argument.as_residual().is_some()))
            .and_then(|declared| ArgumentTypes::new(self.ctx, declared, args));
        for (position, argument) in args.iter().enumerate() {
            if let Some(list) = spread(argument) {
                self.slot("spread list", &list, &[MetaTy::type_list()])?;
                continue;
            }
            match argument {
                TyArg::Ty(ty) => self.ty(ty)?,
                TyArg::Origin(..) => {}
                TyArg::Val(_) => {
                    let expected = types
                        .as_ref()
                        .and_then(|types| types.at(self.ctx, self.types.params(), position));
                    self.value_argument(argument, expected)?;
                }
            }
        }
        Ok(())
    }

    /// The value argument `argument`, of the type `expected` when its
    /// parameter's declaration gives one.
    fn value_argument(&mut self, argument: &TyArg, expected: Option<MetaTy>) -> Held {
        if let Some(ty) = argument.as_type_value() {
            return self.ty(ty);
        }
        match (argument.as_residual(), expected) {
            (Some(value), Some(expected)) => self.slot("value argument", value, &[expected]),
            (Some(value), None) => self.expression(value),
            (None, _) => argument
                .as_value()
                .map_or(Ok(()), |value| self.value(value)),
        }
    }

    /// A closed value's types.
    fn value(&mut self, value: &CtValue) -> Held {
        match value {
            CtValue::Type(ty) => self.ty(ty),
            CtValue::Tuple(values)
            | CtValue::List(values)
            | CtValue::Set {
                elements: values, ..
            } => values.iter().try_for_each(|value| self.value(value)),
            _ => Ok(()),
        }
    }

    /// An expression standing for a type. A trait is one too, whose own type
    /// is its metatype: `Trait` of `TypeList[Trait: type_of(AnyType), …]`.
    fn type_expression(&mut self, value: &ParamExpr) -> Held {
        let names_trait = value
            .meta()
            .as_value()
            .is_some_and(|ty| matches!(ty.kind(), TyKind::AnyTrait(_)));
        if names_trait {
            self.expression(value)
        } else {
            self.slot("dependent type", value, &[MetaTy::Type])
        }
    }

    /// `value` in a type's or an argument's `slot`, which holds a value of
    /// one of the types `accepted`.
    fn slot(&mut self, slot: &str, value: &ParamExpr, accepted: &[MetaTy]) -> Held {
        let meta = value.meta();
        let fits = |expected: &MetaTy| {
            meta.erased() == expected.erased()
                || meta.is_trait_metatype_of(expected)
                || meta.is_list_of(expected)
        };
        if !accepted.iter().any(fits) {
            return Err(format!(
                "{slot} `{value}` has type `{meta}`, not `{}`",
                accepted[0]
            ));
        }
        self.expression(value)
    }

    /// The uses in `value` and in the expressions and types it holds.
    fn expression(&mut self, value: &ParamExpr) -> Held {
        match value.kind() {
            ParamKind::ListTabulate { count, element } => {
                self.expression(count)?;
                let index = Slot {
                    id: None,
                    ty: Some(MetaTy::int()),
                };
                return self.signature(vec![index], |uses| uses.expression(element));
            }
            ParamKind::DeclRef(binder) => self.reference(binder, Some(value.meta()))?,
            ParamKind::IndexRef { depth, index } => {
                self.index_reference((*depth, *index), value.meta())?;
            }
            ParamKind::Hole { .. } => {
                return Err(format!("`{value}` holds an unbound hole"));
            }
            ParamKind::Unsolved => {
                return Err(format!("`{value}` holds an unsolved parameter"));
            }
            // A list of values is the sequence of a local display binding,
            // which an element or a length query reads.
            ParamKind::Apply { .. } if !is_value_or_values(value.meta()) => {
                return Err(format!(
                    "`{value}` applies to a `{}` result, not a value",
                    value.meta()
                ));
            }
            _ => {}
        }
        value
            .embedded_types()
            .into_iter()
            .try_for_each(|ty| self.ty(ty))?;
        value
            .operands()
            .into_iter()
            .try_for_each(|operand| self.expression(operand))
    }

    /// The use of `binder`, at the type `used` when the use spells one.
    fn reference(&self, binder: &ParamRef, used: Option<&MetaTy>) -> Held {
        if is_contract_binder(&binder.id) {
            return Ok(());
        }
        let inner = self
            .signatures
            .iter()
            .rev()
            .flatten()
            .find(|slot| slot.id.as_ref() == Some(&binder.id));
        let declared = match inner {
            Some(slot) => slot.ty.as_ref(),
            None => Some(self.scope.get(&binder.id).ok_or_else(|| {
                format!(
                    "invalid use of parameter with no declaration `{}` of `{}`",
                    binder.name, binder.id.owner
                )
            })?),
        };
        let Some((used, declared)) = used.zip(declared) else {
            return Ok(());
        };
        // A pack's spread is its list binder's own `TyKind::Param`, so a
        // type names a list there.
        if used == declared
            || used.is_unresolved_struct(declared)
            || (used.is_type() && declared.is_type_list())
        {
            return Ok(());
        }
        Err(format!(
            "reference to parameter `{}` with incorrect type `{used}`: it is defined with type \
             `{declared}`",
            binder.name
        ))
    }

    /// The use of the parameter `index` of the signature `depth` out from
    /// the innermost, at the type `used`.
    fn index_reference(&self, (depth, index): (u32, u32), used: &MetaTy) -> Held {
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
        match &slot.ty {
            Some(declared) if declared != used => Err(format!(
                "type of index reference {depth}.{index}, `{used}`, does not match parameter \
                 type `{declared}`"
            )),
            _ => Ok(()),
        }
    }
}

/// The type of a vector's length.
fn length() -> MetaTy {
    MetaTy::value(simd_length_ty())
}

/// Whether `meta` is a value's type, or a list of values'.
fn is_value_or_values(meta: &MetaTy) -> bool {
    match meta {
        MetaTy::Value(_) => true,
        MetaTy::ParamList(element) => matches!(**element, MetaTy::Value(_)),
        _ => false,
    }
}

/// The types a struct's value parameters have once an application's arguments
/// bind their siblings, which a parameter typed by one names (`v: T`, `t:
/// Tag[n=n]`), as upstream's `StructType::verifySymbolUses` rebinds each.
struct ArgumentTypes<'g> {
    declared: DeclaredParams<'g>,
    evaluator: ParameterEvaluator<'g>,
}

impl<'g> ArgumentTypes<'g> {
    /// `None` when an argument does not import.
    fn new(ctx: &Context, generator: &'g GeneratorType, args: &[TyArg]) -> Option<Self> {
        let arguments = import_ty_args(ctx, args).ok()?;
        let declared = DeclaredParams::new(ctx, generator);
        let mut evaluator = ParameterEvaluator::new();
        for (id, origin) in declared.origins(&arguments) {
            evaluator.set_origin_binding(id, origin);
        }
        for (param, argument) in declared.aligned(&arguments) {
            param.bind(ctx, argument, &mut evaluator);
        }
        Some(Self {
            declared,
            evaluator,
        })
    }

    /// The type of the parameter at `position`, the declared one where a
    /// binding does not fit it; `None` when the parameter there is no value.
    fn at(&self, ctx: &Context, params: &ExportContext, position: usize) -> Option<MetaTy> {
        let param = self.declared.params().get(position)?;
        if !matches!(param.decl, DeclExtra::Value { .. }) {
            return None;
        }
        let ty = self.evaluator.rebound_type(ctx, param.input);
        export_meta(ctx, params, ty.unwrap_or(param.input)).ok()
    }
}
