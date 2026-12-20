//! Parameter uses: which of a generic function's compile-time parameters,
//! its own and, for a method, its struct's, its body and signature read,
//! the analysis upstream's `RemoveUnusedParams` runs before it drops a
//! parameter from a generator.
//!
//! MIR names a binder by its identity wherever it refers to one: a type
//! parameter, a dependent type, a parameter expression, a call's parameter
//! arguments. So the walk is structural, after MLIR's walk over every
//! attribute and type an operation holds: it visits the value's serialized
//! form, and a `(owner, slot)` pair spelling one of the function's binders
//! is a read of it. A pair that only happens to spell one counts too, which
//! keeps a parameter and never drops one. A method's struct spelled with
//! no arguments is its `Self` (a receiver, `out self`, a `Self` result),
//! which reads the struct's parameters as the struct spelled with them
//! does.
//!
//! Upstream's walk runs over the structural types `LowerLIT` left, so a
//! struct type in a signature, a slot, a register, or a place reads only
//! the arguments its lowered layout reads ([`StructReads`]). A struct type
//! is read whole where upstream's IR keeps it nominal: a type value (a
//! call's parameter arguments, a compile-time constant or condition), and
//! the lifecycle member a copy, a move, or a drop runs: upstream's
//! destructor and copy/move insertion leaves a call of it, so a declared
//! member reads the value's arguments at the struct parameters it kept,
//! when its removals are at hand, and all of them otherwise, while a
//! synthesized one reads what its fields' members read. A call of a member of the struct (a method call, a
//! subscript, a resolved operator, an iteration step) passes the member's
//! parameters as values, so it reads the receiver's arguments at the
//! struct parameters the member kept, when the member's removals are at
//! hand; otherwise, and for an undeclared callee that may run a member (a
//! constructor, a builtin such as `len`), every type the instruction names
//! is read whole (of a method call's place, only the type it designates,
//! the root and projections addressing it reading their layout).
//!
//! Two further reads are not identities: a callable value parameter's or
//! a pack's runtime reads go through the slot its name binds, and a body nested in the function
//! (named `f$…`) reads the binders of its enclosing scope its own analysis
//! kept, as upstream's `RemoveUnusedParams` reads a lifted closure's
//! generator after removing its unused parameters. A body lifted from the
//! function (named `$comptime$f$…`, `$default$f$…`) reads the binders it
//! declares that its own analysis kept, as upstream's lifted function is an
//! ordinary generator, and an application of it reads nothing in its
//! arguments for the binders it removed, as upstream rewrote the
//! application without them. A nested or lifted body whose analysis is not
//! at hand reads every parameter. A body nested in a `comptime for` is a
//! generator over the loop's binder as well, which it removes when it
//! never reads it. A nested body declared beside the function, in a
//! declaration enclosing it, reads the binders of its scope its own
//! analysis kept, and all of them when that is not at hand.

use crate::mir::struct_reads::{LayoutReads, StructReads};
use crate::mir::verify::{
    instruction_operand_regs, instruction_places_mut, instruction_result_regs,
};
use crate::mir::{
    ErrorSlot, MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr,
    MirParamArg, MirPlace, MirSubscriptArg, MirTerm, Reg, TyArg, UseMode, close_over_fields,
    destroyed_structs, function_register_reads, instruction_regions, instruction_regions_mut,
    instruction_slots, instruction_subscript_call, loop_breaks_mut, receiver_value_ty,
    retire_unnamed_registers, supplied_parameter_arguments,
};
use mojito_hir::hir::VarId;
use mojito_types::ct::CtValue;
use mojito_types::param_expr::{ParamId, ParamKind};
use mojito_types::types::{ParamDecl, Ty, TyKind};
use serde::Serialize;
use serde::ser;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;

/// The parameters upstream's `RemoveUnusedParams` removes from `name`.
///
/// For a top-level function they are its own compile-time parameters and,
/// for a method, its struct's, as upstream's method generator lists them
/// before its own; for a nested one the parameters of the declarations it is
/// nested in, the binders of the `comptime for` regions each is declared
/// in, and the struct's when the outermost is a method, beside its own, as
/// upstream's lifted closure inherits them; for a lifted one (`$comptime$f$…`,
/// `$default$f$…`) every binder it declares; each that nothing in its body
/// `function` or its declaration's signature reads, sorted by owner and
/// slot. A nested body `function` names reads the candidates its own
/// removals `nested` keep, and a lifted body the binders it declares that
/// they keep; one `nested` does not answer reads them all.
///
/// A runtime default is not a read, since every call omitting it evaluates
/// it at the call ([`crate::mir::fill_omitted_arguments`]), as upstream's
/// callee names none. `__toplevel__` and a function without a declaration
/// have no candidates. A callable value
/// parameter is a candidate like any other: a call through it reads it, and
/// the elaborator binds no runtime closure or environment for one it
/// removed.
///
/// A call of a member whose removals `callees` answers reads only the
/// receiver's arguments at the struct parameters that member kept, as a
/// drop, copy, or move running a declared lifecycle member it answers reads
/// only the value's arguments at the parameters that member kept.
pub fn unread_parameters<'a>(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    nested: &Removals<'a>,
    callees: &Removals<'a>,
) -> UnreadParameters {
    declarations.function(name).map_or_default(|declaration| {
        unread_parameters_of(name, function, declaration, declarations, nested, callees)
    })
}

/// [`unread_parameters`] of `name` so declared.
///
/// The signature read is `declaration`'s, as the generator with its unused
/// arguments removed declares it ([`crate::mir::without_removed_arguments`]).
pub fn unread_parameters_of<'a>(
    name: &str,
    function: &MirFunction,
    declaration: &MirFunctionDeclaration,
    declarations: &MirDeclarations,
    nested: &Removals<'a>,
    callees: &Removals<'a>,
) -> UnreadParameters {
    let structs = StructReads::with_members(declarations, callees);
    let Some(mut reads) =
        ParameterReads::new(name, declaration, declarations, &structs, nested, callees)
    else {
        return UnreadParameters::default();
    };
    reads.walker.body(function);
    reads.walker.nominal_reads(function, declarations);
    let read_by_slot = slot_reads(function, &reads.candidates);
    reads.finish(&read_by_slot)
}

/// One census of [`unread_parameters_of`] in progress.
///
/// A reader of another form of the body, such as its `kgen.generator` op,
/// drives it value by value: the walk over the signature is done, and the
/// body's values are read as they are handed over.
///
/// A value is read by its lowered layout ([`Self::layout`]), as every
/// instruction and register type of a body is, or whole ([`Self::whole`]),
/// where upstream's IR keeps a type nominal.
pub struct ParameterReads<'d, 'a> {
    walker: Walker<'d, 'a, 'd>,
    candidates: Vec<&'d ParamDecl>,
    declarations: &'d MirDeclarations,
}

impl<'d, 'a> ParameterReads<'d, 'a> {
    /// The census of `name`, so declared, its signature read; `None` when
    /// it has no candidate parameters ([`unread_parameters_of`]). A nested
    /// or lifted body a value names reads what `nested` answers it kept,
    /// and a member call what `callees` answers its member kept, as
    /// `structs`, built with the same `callees`, answers a lifecycle
    /// member's reads.
    pub fn new(
        name: &'d str,
        declaration: &'d MirFunctionDeclaration,
        declarations: &'d MirDeclarations,
        structs: &'d StructReads<'d, 'a>,
        nested: &'d Removals<'a>,
        callees: &'d Removals<'a>,
    ) -> Option<Self> {
        if name == "__toplevel__" {
            return None;
        }
        let candidates = candidate_parameters(name, declaration, declarations);
        if candidates.is_empty() {
            return None;
        }
        let structure = method_struct(name, declarations);
        let mut owners: Vec<&str> = Vec::new();
        for decl in &candidates {
            if !owners.contains(&&*decl.id().owner) {
                owners.push(&decl.id().owner);
            }
        }
        let mut bodies: Vec<&str> = owners
            .iter()
            .copied()
            .filter(|owner| {
                structure
                    .as_ref()
                    .is_none_or(|(spelled, _)| spelled != owner)
            })
            .collect();
        // A function the check lifts from a body calls that body's nested
        // functions (`W.go$mk` from `$comptime$W.go$c0`), which read the
        // binders they keep.
        let lifted_from = match mojito_symbol::symbol::lifted_owner(name) {
            Some(mojito_symbol::symbol::LiftedOwner::Numbered(owner)) => Some(owner),
            _ => None,
        };
        for body in std::iter::once(name).chain(lifted_from) {
            if !bodies.contains(&body) {
                bodies.push(body);
            }
        }
        let mut walker = Walker::new(owners, nested);
        walker.bodies = bodies;
        walker.declarations = Some(declarations);
        walker.structs = Some(structs);
        walker.layout = true;
        walker.callees = Some(callees);
        walker.signature(declaration);
        Some(Self {
            walker,
            candidates,
            declarations,
        })
    }

    /// Read `value` as the body's instructions are read: a struct type in
    /// it reads only the arguments its lowered layout reads.
    pub fn layout<T: Serialize + ?Sized>(&mut self, value: &T) {
        self.walker.layout = true;
        self.walker.visit(value);
    }

    /// Read `ty` as the body's register types are read, by its layout.
    pub fn layout_ty(&mut self, ty: &Ty) {
        self.walker.layout = true;
        self.walker.ty(ty);
    }

    /// Read `value` whole, every binder it names.
    pub fn whole<T: Serialize + ?Sized>(&mut self, value: &T) {
        self.walker.layout = false;
        self.walker.visit(value);
    }

    /// Read `ty` whole, every binder it names.
    pub fn whole_ty(&mut self, ty: &Ty) {
        self.walker.layout = false;
        self.walker.ty(ty);
    }

    /// Read what the lifecycle `member` running on a value of `ty` reads
    /// of its arguments ([`StructReads::member_reads`]).
    pub fn member(&mut self, ty: &Ty, member: &'static str) {
        self.walker.layout = false;
        if let Some(reads) = self.walker.member_reads(ty, member) {
            self.walker.visit(&reads);
        }
    }

    /// Read a call of the member `callee` on a value of type `receiver`,
    /// with its own `parts`, as a body's walk reads a member call: whether
    /// it read it, which it does only with the member's removals at hand.
    /// `own_recorded` judges whether the call records the member's kept
    /// own parameters.
    pub fn member_call<T: Serialize + ?Sized>(
        &mut self,
        callee: &str,
        receiver: Option<&Ty>,
        parts: &T,
        own_recorded: impl FnOnce(&[&ParamDecl]) -> bool,
    ) -> bool {
        self.walker.layout = false;
        let declarations = self.declarations;
        self.walker
            .member_call(declarations, callee, receiver, parts, own_recorded)
    }

    /// Read a call of `callee`, its result of type `constructed`, as the
    /// copy or move it lowers when it is a copy or move constructor the
    /// struct's member table records, with its own `parts`: whether it is
    /// one. `own_recorded` is as [`Self::member_call`]'s.
    pub fn constructor_call<T: Serialize + ?Sized>(
        &mut self,
        callee: &str,
        constructed: Option<&Ty>,
        parts: &T,
        own_recorded: impl FnOnce(&[&ParamDecl]) -> bool,
    ) -> bool {
        self.walker.layout = false;
        let declarations = self.declarations;
        self.walker
            .constructor_call(declarations, callee, constructed, parts, own_recorded)
    }

    /// Read a call of `callee` on a receiver whose value type is `dying`
    /// as the drop it lowers when it is the destructor the struct's member
    /// table records, with its own `parts`: whether it is one.
    /// `own_recorded` is as [`Self::member_call`]'s.
    pub fn destructor_call<T: Serialize + ?Sized>(
        &mut self,
        callee: &str,
        dying: Option<&Ty>,
        parts: &T,
        own_recorded: impl FnOnce(&[&ParamDecl]) -> bool,
    ) -> bool {
        self.walker.layout = false;
        let declarations = self.declarations;
        self.walker
            .destructor_call(declarations, callee, dying, parts, own_recorded)
    }

    /// Read the `__deinit__` of each struct the values `pending` tear
    /// down reach, each beside whether it dies whole or only its fields
    /// ([`close_over_fields`]).
    pub fn destroyed(&mut self, pending: Vec<(Ty, bool)>) {
        let declarations = self.declarations;
        let destroyed = close_over_fields(pending, &|name| {
            declarations
                .structure(name)
                .map(|structure| structure.fields.as_slice())
        });
        for ty in &destroyed.structs {
            self.member(ty, "__deinit__");
        }
    }

    /// The candidates whose read takes a slot
    /// ([`mojito_types::types::binder_read_takes_slot`]), by the name a
    /// lowered body's allocation for it carries.
    pub fn slot_binders(&self) -> HashSet<&'d str> {
        slot_binder_names(&self.candidates)
    }

    /// The census's answer, the candidates named in `slot_reads` read too
    /// ([`Self::slot_binders`]).
    pub fn finish(self, slot_reads: &HashSet<String>) -> UnreadParameters {
        let Self {
            walker, candidates, ..
        } = self;
        if walker.reads_all {
            return UnreadParameters::default();
        }
        let read = |decl: &ParamDecl| {
            let id = decl.id();
            walker
                .owners
                .iter()
                .position(|owner| **owner == *id.owner)
                .is_some_and(|owner| walker.slots.contains(&(owner, id.slot)))
                || slot_reads.contains(decl.name().trim_start_matches('*'))
                || walker
                    .nested_removals
                    .iter()
                    .any(|removed| !removed.contains(id))
        };
        // A value pack's arguments bind its list binder, so the pack's
        // visible binder and its list binder are kept or removed together.
        let partner = |decl: &ParamDecl| {
            candidates.iter().copied().find(|other| {
                decl.pack_list_ref()
                    .is_some_and(|list| list.id == *other.id())
                    || other
                        .pack_list_ref()
                        .is_some_and(|list| list.id == *decl.id())
            })
        };
        let mut unread: Vec<ParamId> = candidates
            .iter()
            .copied()
            .filter(|decl| !read(decl) && partner(decl).is_none_or(|partner| !read(partner)))
            .map(|decl| decl.id().clone())
            .collect();
        unread.sort();
        let mut member_callees = walker.member_callees;
        member_callees.extend(walker.structs.into_iter().flat_map(StructReads::consulted));
        UnreadParameters {
            params: unread,
            member_callees,
        }
    }
}

/// The parameters [`unread_parameters`] found unread, and the member
/// callees, called or run by a drop, copy, or move, whose removals the walk
/// relied on.
#[derive(Debug, Default)]
pub struct UnreadParameters {
    pub params: Vec<ParamId>,
    pub member_callees: BTreeSet<String>,
}

/// The removals of a body the function being analyzed names, by its name:
/// `None` when its analysis is not at hand.
pub type Removals<'a> = dyn Fn(&str) -> Option<&'a [ParamId]> + 'a;

/// A body's unread compile-time parameters once its calls pass none for
/// their callees' removed parameters, beside the callees that relied on.
///
/// The callees are sorted, each with the removals relied on: upstream's
/// `RemoveUnusedParams` reads a generator so once its walk callees first
/// has rewritten each call.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ForwardedParameters {
    pub unread: Vec<ParamId>,
    pub discounted: Vec<(String, Vec<ParamId>)>,
}

/// Drop from the one call `instruction` the arguments it passes for its
/// callee's removed parameters, `removed(callee)`, its regions aside.
///
/// It is the rewrite [`without_removed_forwards`] makes of each call of a
/// body, which a reader of another form of the body hands each instruction
/// it stands for over to. Returns the callee when it dropped one.
pub fn drop_removed_parameter_arguments<'a>(
    instruction: &mut MirInstr,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
) -> Option<String> {
    drop_instruction_arguments(instruction, declarations, removed, Spellings::Drop)
}

/// A call of a function by itself: a direct call, a resolved method call,
/// a resolved operator, or a subscript read of its accessor
/// ([`recursive_call`]).
pub struct RecursiveCall<'i> {
    decls: &'i [ParamDecl],
    arguments: &'i [MirParamArg],
    instantiated: &'i [TyArg],
    /// Where the call's receiver comes from, whose type spells the
    /// struct parameters it passes.
    pub receiver: RecursiveReceiver<'i>,
}

impl RecursiveCall<'_> {
    /// The compile-time parameters of `name` the call supplies as
    /// themselves, its receiver of type `receiver` included, each once.
    ///
    /// A parameter is supplied by an explicit argument or, inferred, by
    /// the call's solved argument when those align with the callee's
    /// binders; a method's struct's, by the receiver's argument at it, or
    /// every one when the receiver is `Self`.
    #[must_use]
    pub fn forwarded_parameters(
        &self,
        name: &str,
        receiver: Option<&Ty>,
        declarations: &MirDeclarations,
    ) -> Vec<ParamId> {
        let mut itself: Vec<ParamId> = supplied_parameter_arguments(self.decls, self.arguments)
            .into_iter()
            .filter(|(decl, argument)| {
                argument.expr.as_ref().is_some_and(|expr| {
                    matches!(expr.kind(), ParamKind::DeclRef(reference) if reference.id == *decl.id())
                })
            })
            .map(|(decl, _)| decl.id().clone())
            .collect();
        if self.instantiated.len() == self.decls.len() {
            itself.extend(
                self.decls
                    .iter()
                    .zip(self.instantiated)
                    .filter(|(decl, argument)| names_parameter(argument, decl))
                    .map(|(decl, _)| decl.id().clone()),
            );
        }
        itself.extend(receiver.map_or_else(Vec::new, |receiver| {
            receiver_forwarded_owner_params(name, receiver, declarations)
        }));
        // A parameter both spelled and inferred is supplied once.
        let mut seen = BTreeSet::new();
        itself.retain(|id| seen.insert(id.clone()));
        itself
    }
}

/// Where a [`RecursiveCall`]'s receiver comes from.
#[derive(Clone, Copy)]
pub enum RecursiveReceiver<'i> {
    /// A static call's spelled receiver.
    Spelled(&'i Ty),
    /// A call's operand 0, which a method's call passes its receiver as
    /// ([`crate::mir::passes_receiver`]).
    Leading(Reg),
    /// A method call's or a subscript read's receiver operand.
    Receiver(Reg),
    /// A resolved operator's left operand.
    Operand(Reg),
    None,
}

/// The call of `name` that `instruction` is, if it is one
/// ([`RecursiveCall`]); a direct call of a function `declarations` does
/// not declare is none.
#[must_use]
pub fn recursive_call<'i>(
    name: &str,
    instruction: &'i MirInstr,
    declarations: &'i MirDeclarations,
) -> Option<RecursiveCall<'i>> {
    match instruction {
        MirInstr::Call {
            func,
            args,
            param_arg_regs,
            instantiated_args,
            receiver,
            ..
        } if func.0 == name => declarations.function(name).map(|callee| {
            let receiver = match (receiver, args.first()) {
                (Some(spelled), _) => RecursiveReceiver::Spelled(spelled),
                (None, Some(&leading)) if crate::mir::passes_receiver(callee) => {
                    RecursiveReceiver::Leading(leading)
                }
                (None, _) => RecursiveReceiver::None,
            };
            RecursiveCall {
                decls: &callee.param_decls,
                arguments: param_arg_regs,
                instantiated: instantiated_args,
                receiver,
            }
        }),
        MirInstr::MethodCall {
            recv,
            resolved: Some(target),
            param_arg_regs,
            param_decls,
            instantiated_args,
            ..
        } if target == name => Some(RecursiveCall {
            decls: param_decls,
            arguments: param_arg_regs,
            instantiated: instantiated_args,
            receiver: RecursiveReceiver::Receiver(*recv),
        }),
        MirInstr::BinOp {
            op,
            a,
            resolved: Some(target),
            ..
        } if target == name && crate::mir::operator_method(*op).is_some() => Some(RecursiveCall {
            decls: &[],
            arguments: &[],
            instantiated: &[],
            receiver: RecursiveReceiver::Operand(*a),
        }),
        MirInstr::Index {
            base: object,
            call: Some(call),
            ..
        }
        | MirInstr::MultiIndex {
            object,
            call: Some(call),
            ..
        } if call.target == name => Some(RecursiveCall {
            decls: &call.param_decls,
            arguments: &call.param_arg_regs,
            instantiated: &call.instantiated_args,
            receiver: RecursiveReceiver::Receiver(*object),
        }),
        _ => None,
    }
}

/// The declared lifecycle members `function`'s drops, copies, and moves
/// run.
///
/// Upstream's destructor and copy/move insertion leaves a call of each: the
/// destructor a drop names, the one a drop naming none runs and, through a
/// synthesized one, its fields' ([`crate::mir::destroyed_structs`]), the
/// constructor a copy or move names, and the one a site naming none runs
/// ([`StructReads::member_symbols`]).
pub fn lifecycle_callees(
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> BTreeSet<String> {
    fn sites<'f>(function: &'f MirFunction, block: &'f MirBlock, out: &mut Vec<LifecycleSite<'f>>) {
        for instruction in &block.instrs {
            out.extend(lifecycle_site(function, instruction));
            for region in instruction_regions(instruction) {
                sites(function, region, out);
            }
        }
    }
    let structs = StructReads::new(declarations);
    let destroyed = destroyed_structs(function, &|name| {
        declarations
            .structure(name)
            .map(|structure| structure.fields.as_slice())
    });
    let mut found: Vec<LifecycleSite<'_>> = destroyed
        .structs
        .iter()
        .map(|ty| (ty, "__deinit__", None))
        .collect();
    sites(function, &function.body, &mut found);
    found
        .into_iter()
        .flat_map(|(ty, member, named)| match named {
            Some(named) => BTreeSet::from([named.to_owned()]),
            None => structs.member_symbols(ty, member),
        })
        .chain(
            destroyed
                .named
                .into_iter()
                .map(|(_, destructor)| destructor),
        )
        .collect()
}

/// The lifted bodies `function`, the body of `name`, or its signature names.
///
/// They are `$comptime$f$…` and `$default$f$…` bodies, of which
/// [`unread_parameters`] reads the binders each kept.
pub fn named_lifted_bodies(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> BTreeSet<String> {
    let mut walker = Walker::new(Vec::new(), &|_| None);
    if let Some(declaration) = declarations.function(name) {
        walker.signature(declaration);
    }
    walker.body(function);
    walker.lifted
}

/// The compile-time parameters of the struct whose method `name`, or the
/// method `name` is nested in, is: upstream's method generator lists them
/// before its own. Empty for a function that is no method.
pub fn method_owner_params<'a>(
    name: &'a str,
    declarations: &'a MirDeclarations,
) -> Vec<&'a ParamDecl> {
    method_struct(name, declarations).map_or_else(Vec::new, |(_, decls)| decls)
}

/// Whether `remove-unused-params` follows a call into the function so
/// declared.
///
/// It does when the function has a parameter a call of it may pass on: a
/// runtime argument, a receiver, or a compile-time parameter of its own or,
/// as a method, its struct's; or is nested in another, whose parameters it
/// may read; or is lifted and declares binders, which its application
/// binds.
pub fn has_parameters(
    declaration: &MirFunctionDeclaration,
    declarations: &MirDeclarations,
) -> bool {
    declaration.has_receiver
        || !declaration.param_names.is_empty()
        || declaration.enclosing.is_some()
        || (declaration.argument_binders().next().is_some()
            && mojito_symbol::symbol::lifted_owner(&declaration.lowered_name).is_some())
        || declaration.argument_binders().any(|decl| {
            mojito_symbol::symbol::owns_binder(&declaration.lowered_name, &decl.id().owner)
        })
        || !method_owner_params(&declaration.lowered_name, declarations).is_empty()
}

/// A compiler-known scalar or KGEN value, whose drop runs no code: a
/// `!kgen.string` is a borrowed descriptor of static text, and a
/// `!kgen.generator` holds nothing.
pub fn has_no_destructor(ty: &Ty) -> bool {
    ty.is_simd()
        || ty.is_bool()
        || ty.is_string_literal()
        || ty.is_numeric_literal()
        || matches!(
            ty.kind(),
            TyKind::None
                | TyKind::Never
                | TyKind::Index
                | TyKind::I1
                | TyKind::Ui8
                | TyKind::KgenDtype
                | TyKind::KgenString
                | TyKind::KgenSimd { .. }
                | TyKind::KgenAddressSimd { .. }
                | TyKind::Generator(_)
        )
}

/// `function`, the body of `name`, with every call dropping the arguments of the callee's
/// removed parameters, `removed(callee)`; `None` when no call drops one.
///
/// It is the body upstream's `RemoveUnusedParams` reads once it has
/// rewritten each call of a callee it processed before. Returns the view and the callees whose calls dropped an argument. The
/// view drops each such argument's register and expression, its entry in
/// the call's `instantiated_args` (when they align with the callee's
/// declarations), and then the instructions that only computed a dropped
/// argument: an unread copy of a slot whose type has no destructor, a
/// built-in operator that cannot trap or that only fed dropped arguments,
/// and anything trivially dead. A removed parameter that the default of a kept parameter the call
/// omits reads keeps its argument, which that default takes its value from.
pub fn without_removed_forwards<'a>(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
) -> Option<(MirFunction, Vec<String>)> {
    removed_forwards_view(name, function, declarations, removed, Spellings::Drop)
}

/// The body of `name` an instance runs, without the operands its calls
/// pass for their callees' removed parameters.
///
/// `function` with every call passing no operand for the callee's removed
/// parameters, `removed(callee)`, and the instructions that only computed
/// one erased, as [`without_removed_forwards`] views it; `None` when no
/// call drops one. It is the body an instance runs once upstream's `RemoveUnusedParams`
/// has rewritten each call of a generator it removed a parameter from: no
/// operation computes the argument, so none can trap (`10 // n` at
/// `n == 0`). A call's `instantiated_args` and a static receiver's
/// arguments keep their spellings, which the elaborator still binds the
/// callee's removed parameters from where they have a value.
pub fn with_removed_forwards_erased<'a>(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
) -> Option<MirFunction> {
    removed_forwards_view(name, function, declarations, removed, Spellings::Keep)
        .map(|(view, _)| view)
}

/// Erase from `function` every instruction that only computes a value
/// nothing reads and that may go without a trace: one
/// [`MirInstr::would_be_trivially_dead`] allows, a copy of a slot whose
/// type has no destructor or of a `callables` slot, a `value.copy` that is
/// the identity ([`MirDeclarations::copy_is_identity`]), as `mem-2-reg`
/// leaves a promoted slot's read, or a built-in operator over such
/// operands, a division included: a possible trap is no memory effect, as
/// [`MirInstr::would_be_trivially_dead`] holds. Repeats until nothing
/// changes, drops the erased registers' types, and returns them.
///
/// A move of a parameter slot whose drop runs no code
/// ([`MirDeclarations::drop_runs_no_code`]) goes when every read of it
/// was a dropped argument's: the argument it handed a call is no longer
/// passed, and nothing is left to destroy. A copy of any other slot stays,
/// since the copy is a call of its own. A slot only stored to goes too,
/// and so does an allocation only stored to, with its stores
/// ([`erase_store_only_allocations`]), but in a `module_scope` body, whose
/// slots are the module's bindings.
pub fn erase_forward_chains(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    callables: &HashSet<VarId>,
    original: &[u32],
    module_scope: bool,
) -> HashSet<u32> {
    let mut erased = HashSet::new();
    let mut forwarded: Vec<u32> = original
        .iter()
        .zip(function_register_reads(function))
        .map(|(before, after)| before.saturating_sub(after))
        .collect();
    loop {
        let reads = function_register_reads(function);
        let before = erased.len();
        let MirFunction {
            body: blocks,
            var_tys,
            reg_types,
            n_params,
            ..
        } = &mut *function;
        let trivial = |reg: &crate::mir::Reg| reg_types.get(&reg.0).is_some_and(has_no_destructor);
        let mut pruned = Vec::new();
        erase_unread(
            blocks,
            &mut |instruction| {
                let mut results = Vec::new();
                instruction_result_regs(instruction, &mut results);
                let forward_only = results.iter().all(|reg| {
                    let index = reg.0 as usize;
                    original.get(index).is_some_and(|reads| *reads > 0)
                        && forwarded.get(index) == original.get(index)
                });
                let erasable = match instruction {
                    MirInstr::UseVar { var, mode, .. } => {
                        callables.contains(var)
                            || var_tys.get(var).is_some_and(has_no_destructor)
                            || (forward_only
                                && matches!(mode, UseMode::Forward | UseMode::Move)
                                && (*var as usize) < *n_params
                                && var_tys
                                    .get(var)
                                    .is_some_and(|ty| declarations.drop_runs_no_code(ty)))
                    }
                    MirInstr::CopyValue { value, .. } => reg_types
                        .get(&value.0)
                        .is_some_and(|ty| declarations.copy_is_identity(ty)),
                    MirInstr::UnOp {
                        a, raises: None, ..
                    } => trivial(a),
                    MirInstr::BinOp {
                        a,
                        b,
                        resolved: None,
                        raises: None,
                        ..
                    } => trivial(a) && trivial(b),
                    _ => instruction.would_be_trivially_dead(reg_types),
                };
                if erasable && forward_only {
                    let mut operands = Vec::new();
                    instruction_operand_regs(instruction, &mut operands);
                    for reg in operands {
                        if let Some(count) = forwarded.get_mut(reg.0 as usize) {
                            *count += 1;
                        }
                    }
                }
                erasable
            },
            &reads,
            &mut erased,
            &mut pruned,
        );
        for (result, values) in pruned {
            let index = result.0 as usize;
            let forward_only = original.get(index).is_some_and(|reads| *reads > 0)
                && forwarded.get(index) == original.get(index);
            if forward_only {
                for value in values {
                    if let Some(count) = forwarded.get_mut(value.0 as usize) {
                        *count += 1;
                    }
                }
            }
        }
        // A module initializer's slots are the module's bindings, which
        // stay observable after it returns.
        if erased.len() == before
            && (module_scope
                || !(erase_store_only_slots(function, declarations)
                    | erase_store_only_allocations(function, &mut erased)))
        {
            break;
        }
    }
    function.reg_types.retain(|reg, _| !erased.contains(reg));
    retire_unnamed_storage(function);
    erased
}

/// Retire the storage no instruction of `function` names any more, which an
/// erasure left behind: its registers' spans and types go as
/// [`retire_unnamed_registers`] drops them (an entry register's never, as
/// the entry defines it), and a local slot takes the `Int` placeholder
/// erased callable storage takes and binds no reference. None then names a
/// parameter an instance removed.
pub fn retire_unnamed_storage(function: &mut MirFunction) {
    retire_unnamed_registers(function);
    let mut named = HashSet::new();
    named_slots(&function.body, &mut named);
    let n_params = function.n_params;
    let unnamed = |slot: &VarId| (*slot as usize) >= n_params && !named.contains(slot);
    for (slot, ty) in &mut function.var_tys {
        if unnamed(slot) {
            *ty = Ty::int();
        }
    }
    function.ref_bindings.retain(|slot| !unnamed(slot));
}

/// Erase the mentions of each typed local slot of `function` nothing reads:
/// every mention of it a whole store (`var.store`), a declaration, or a drop
/// or consumption of a type whose drop runs no code ([`slot_marker`]), as
/// upstream erases an allocation that is only stored to. The stored
/// registers become unread, and [`retire_unnamed_storage`] retires the
/// slot. The function's error slot is read by its `error_return` exits,
/// which hand the stored error to the caller. Returns whether any slot had
/// a mention.
fn erase_store_only_slots(function: &mut MirFunction, declarations: &MirDeclarations) -> bool {
    fn census(block: &MirBlock, read: &mut HashSet<VarId>) {
        for instruction in &block.instrs {
            match &**instruction {
                MirInstr::DefVar { .. }
                | MirInstr::DeclareVar { .. }
                | MirInstr::DropVar { .. }
                | MirInstr::ConsumeVar { .. } => {}
                MirInstr::DropPlace { place, .. } if place.through.is_none() => {}
                _ => read.extend(instruction_slots(instruction)),
            }
            for region in instruction_regions(instruction) {
                census(region, read);
            }
        }
    }
    fn erase(block: &mut MirBlock, dead: &HashSet<VarId>) {
        block
            .instrs
            .retain(|instruction| slot_marker(instruction).is_none_or(|var| !dead.contains(&var)));
        for instruction in &mut block.instrs {
            for region in instruction_regions_mut(instruction) {
                erase(region, dead);
            }
        }
    }
    let mut read: HashSet<VarId> = function
        .error_slot
        .and_then(ErrorSlot::var)
        .into_iter()
        .collect();
    census(&function.body, &mut read);
    let dead: HashSet<VarId> = (function.n_params..function.var_names.len())
        .filter_map(|slot| VarId::try_from(slot).ok())
        .filter(|slot| {
            !read.contains(slot)
                && function
                    .var_tys
                    .get(slot)
                    .is_some_and(|ty| declarations.drop_runs_no_code(ty))
        })
        .collect();
    let mut marked = false;
    for_each_slot_marker(&function.body, &mut |var| marked |= dead.contains(&var));
    if !marked {
        return false;
    }
    erase(&mut function.body, &dead);
    true
}

/// Erase from the lowered body `function` each allocation that only
/// `pop.store`s write through, with those stores and its lifetime markers,
/// as `mem-2-reg` erases an allocation only stored to, adding its register to `erased`. A destroy
/// of its value reads its address, so only one whose value nothing
/// destroys goes; the function's error allocation stays, which its
/// `error_return` exits read. Returns whether any went.
fn erase_store_only_allocations(function: &mut MirFunction, erased: &mut HashSet<u32>) -> bool {
    fn census(
        block: &MirBlock,
        allocations: &mut BTreeSet<u32>,
        read: &mut HashSet<u32>,
        operands: &mut Vec<crate::mir::Reg>,
    ) {
        for instruction in &block.instrs {
            operands.clear();
            match &**instruction {
                MirInstr::StackAllocation { dest, .. } => {
                    allocations.insert(dest.0);
                }
                MirInstr::PopStore { value, .. } => operands.push(*value),
                MirInstr::StackAllocLifetimeStart { .. }
                | MirInstr::StackAllocLifetimeEnd { .. } => {}
                _ => instruction_operand_regs(instruction, operands),
            }
            read.extend(operands.iter().map(|reg| reg.0));
            for region in instruction_regions(instruction) {
                census(region, allocations, read, operands);
            }
        }
        read.extend(
            crate::mir::terminator_regs(&block.term)
                .into_iter()
                .map(|reg| reg.0),
        );
    }
    fn erase(block: &mut MirBlock, dead: &BTreeSet<u32>) {
        crate::mir::erase_lifetime_markers(block, &|value| dead.contains(&value.0));
        block.instrs.retain(|instruction| match &**instruction {
            MirInstr::StackAllocation { dest, .. } => !dead.contains(&dest.0),
            MirInstr::PopStore { pointer, .. } => !dead.contains(&pointer.0),
            _ => true,
        });
        for instruction in &mut block.instrs {
            for region in instruction_regions_mut(instruction) {
                erase(region, dead);
            }
        }
    }
    let mut allocations = BTreeSet::new();
    let mut read: HashSet<u32> = function
        .error_slot
        .and_then(ErrorSlot::address)
        .map(|reg| reg.0)
        .into_iter()
        .collect();
    census(&function.body, &mut allocations, &mut read, &mut Vec::new());
    allocations.retain(|allocation| !read.contains(allocation));
    if allocations.is_empty() {
        return false;
    }
    erase(&mut function.body, &allocations);
    erased.extend(allocations);
    true
}

/// Call `visit` with the slot of every store, declaration, drop, and
/// consumption in `block` and their regions ([`slot_marker`]).
fn for_each_slot_marker(block: &MirBlock, visit: &mut dyn FnMut(VarId)) {
    for instruction in &block.instrs {
        if let Some(var) = slot_marker(instruction) {
            visit(var);
        }
        for region in instruction_regions(instruction) {
            for_each_slot_marker(region, visit);
        }
    }
}

/// The slots `block` and their regions name, a `try`'s error slot
/// included.
fn named_slots(block: &MirBlock, named: &mut HashSet<VarId>) {
    for instruction in &block.instrs {
        named.extend(instruction_slots(instruction));
        for region in instruction_regions(instruction) {
            named_slots(region, named);
        }
    }
}

/// The slot `instruction` stores whole, declares, drops, or consumes in
/// place, if it is one of those.
pub const fn slot_marker(instruction: &MirInstr) -> Option<VarId> {
    match instruction {
        MirInstr::DefVar { var, .. }
        | MirInstr::DeclareVar { var }
        | MirInstr::DropVar { var, .. }
        | MirInstr::ConsumeVar { var } => Some(*var),
        MirInstr::DropPlace { place, .. } if place.through.is_none() => Some(place.root),
        _ => None,
    }
}

/// The type of the receiver a call of a struct member runs on.
///
/// That is the value a method call's receiver operand passes (the
/// referent of a reference), a witness call's type value, a resolved
/// operator's left operand, or a subscript's object; `None` for any other
/// instruction.
pub fn member_receiver_ty<'f>(
    function: &'f MirFunction,
    instruction: &'f MirInstr,
) -> Option<&'f Ty> {
    let register = match instruction {
        MirInstr::CallParam { callee, .. } => return Some(&callee.ty),
        MirInstr::MethodCall { recv, .. } => recv,
        MirInstr::BinOp { a, .. } => a,
        MirInstr::Index { base, .. } => base,
        MirInstr::MultiIndex { object, .. } => object,
        MirInstr::MultiSet { receiver, .. } => receiver,
        _ => return None,
    };
    function.reg_types.get(&register.0).map(receiver_value_ty)
}

/// Whether a `pointer.bitcast` from `from` to `to` is a view.
///
/// That is a cast between types `LowerLIT` makes one, or between addresses
/// of one struct at other arguments, as `lower-memory` casts the address a
/// load or store reads through. Its operand is the view after `LowerLIT`,
/// so it reads its types' layout alone.
pub fn is_view_cast(to: &Ty, from: &Ty) -> bool {
    let struct_name = |ty: &Ty| match ty.kind() {
        TyKind::KgenPointer { element, .. } => element
            .kind()
            .as_non_simd_struct()
            .map(|(name, _)| name.to_string()),
        _ => None,
    };
    mojito_types::types::lit_lowered_type(to) == mojito_types::types::lit_lowered_type(from)
        || struct_name(to).is_some_and(|name| struct_name(from).as_ref() == Some(&name))
}

/// Whether `callee` is the `__copyinit__` or `__moveinit__` the member
/// table of the struct `constructed` records: the call a copy or move of
/// that struct lowers to.
pub fn is_lifecycle_constructor_call(
    declarations: &MirDeclarations,
    callee: &str,
    constructed: Option<&Ty>,
) -> bool {
    let Some((name, _)) = constructed.and_then(|ty| ty.kind().as_non_simd_struct()) else {
        return false;
    };
    ["__copyinit__", "__moveinit__"]
        .iter()
        .any(|member| declarations.lifecycle_member(name, member) == Some(callee))
}

/// The parameters of the struct whose method `name` is that a call of
/// `name` on a `receiver` of that type passes as themselves: each the
/// receiver's argument at it names, every one when the receiver is `Self`.
fn receiver_forwarded_owner_params(
    name: &str,
    receiver: &Ty,
    declarations: &MirDeclarations,
) -> Vec<ParamId> {
    let receiver = match receiver.kind() {
        TyKind::Ref(reference) => &reference.referent,
        _ => receiver,
    };
    let Some((struct_name, arguments)) = receiver.kind().as_non_simd_struct() else {
        return Vec::new();
    };
    if mojito_symbol::symbol::split_method_symbol(name)
        .is_none_or(|(owner, _)| owner != *struct_name)
    {
        return Vec::new();
    }
    let decls = method_owner_params(name, declarations);
    if arguments.len() != decls.len() {
        return Vec::new();
    }
    decls
        .iter()
        .zip(arguments)
        .filter(|(decl, argument)| names_parameter(argument, decl))
        .map(|(decl, _)| decl.id().clone())
        .collect()
}

/// Whether the argument `argument` is the parameter `decl`
/// itself.
fn names_parameter(argument: &TyArg, decl: &ParamDecl) -> bool {
    let id = decl.id();
    match argument {
        TyArg::Ty(ty) => matches!(ty.kind(), TyKind::Param { binder, .. } if binder.id == *id),
        TyArg::Origin(mojito_types::origin::Origin::Param(origin), ..) => {
            matches!(decl, ParamDecl::Origin { origin: declared, .. } if declared == origin)
        }
        TyArg::Origin(..) => false,
        value @ TyArg::Val(_) => match value.as_decl_ref() {
            Some(binder) => binder.id == *id,
            None => decl
                .pack_value()
                .is_some_and(|pack| value.as_value() == Some(&pack)),
        },
    }
}

/// The parameters `unread_parameters` may remove from `name`: its own
/// compile-time parameters and, for a method, its struct's, or for a nested
/// function, whose own parameters' owner is its source name, those and its
/// enclosing declarations' parameters, with the binders of the `comptime for`
/// regions each is declared in, each once. A lifted function binds
/// every binder it declares by its own arguments, whoever owns it, as
/// upstream's lifted function is an ordinary generator.
fn candidate_parameters<'d>(
    name: &'d str,
    declaration: &'d MirFunctionDeclaration,
    declarations: &'d MirDeclarations,
) -> Vec<&'d ParamDecl> {
    if mojito_symbol::symbol::lifted_owner(name).is_some() {
        return declaration.argument_binders().collect();
    }
    let mut candidates: Vec<&ParamDecl> = Vec::new();
    // A nested body's own parameters, and a closure method's, keep the
    // owner their source declaration gave them.
    if declaration.enclosing.is_some() || declaration.is_closure_method() {
        candidates.extend(declaration.argument_binders());
        candidates.extend(declaration.mutability_binders());
        candidates.extend(&declaration.region_binders);
    } else {
        candidates.extend(
            declaration
                .argument_binders()
                .chain(declaration.mutability_binders())
                .filter(|decl| mojito_symbol::symbol::owns_binder(name, &decl.id().owner)),
        );
    }
    // A method's struct parameters, and those of the struct whose method a
    // nested body is declared in: upstream's method generator lists them
    // before its own, and the lifted closure's generator inherits them.
    for decl in method_owner_params(name, declarations) {
        if !candidates.iter().any(|seen| seen.id() == decl.id()) {
            candidates.push(decl);
        }
    }
    let mut link = declaration
        .enclosing
        .as_deref()
        .and_then(|enclosing| declarations.function(enclosing));
    while let Some(enclosing) = link {
        for decl in enclosing
            .argument_binders()
            .chain(enclosing.mutability_binders())
            .chain(&enclosing.region_binders)
        {
            if !candidates.iter().any(|seen| seen.id() == decl.id()) {
                candidates.push(decl);
            }
        }
        link = enclosing
            .enclosing
            .as_deref()
            .and_then(|enclosing| declarations.function(enclosing));
    }
    candidates
}

/// The struct whose method `name`, or the outermost declaration `name` is
/// nested in, is, by its spelling, with its compile-time parameters.
fn method_struct<'a>(
    name: &'a str,
    declarations: &'a MirDeclarations,
) -> Option<(&'a str, Vec<&'a ParamDecl>)> {
    let mut root = name;
    while let Some(enclosing) = declarations
        .function(root)
        .and_then(|declaration| declaration.enclosing.as_deref())
    {
        root = enclosing;
    }
    let (owner, _) = mojito_symbol::symbol::split_method_symbol(root)?;
    declarations
        .structure(owner)
        .map(|structure| &structure.param_decls)
        .or_else(|| {
            declarations
                .trait_declaration(owner)
                .map(|declaration| &declaration.param_decls)
        })
        .map(|decls| (owner, decls.iter().collect()))
}

/// The slots of `function` that a callable value parameter among `decls`
/// binds. Its value is a compile-time one, so copying or dropping the slot
/// runs no code.
fn callable_parameter_slots<'d>(
    function: &MirFunction,
    decls: impl IntoIterator<Item = &'d ParamDecl>,
) -> HashSet<VarId> {
    let names: HashSet<&str> = decls
        .into_iter()
        .filter(|decl| {
            matches!(
                decl,
                ParamDecl::Value { callable_default, .. }
                    if callable_default.is_some() || decl.binds_callables()
            )
        })
        .map(ParamDecl::name)
        .collect();
    function
        .var_names
        .iter()
        .enumerate()
        .filter(|(_, name)| names.contains(name.as_str()))
        .map(|(slot, _)| slot as VarId)
        .collect()
}

/// Whether a view of a body drops a removed parameter's argument from a
/// call's `instantiated_args` and its static receiver, as
/// [`without_removed_forwards`] does, or keeps them, as
/// [`with_removed_forwards_erased`] does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spellings {
    Drop,
    Keep,
}

/// The view of `function` that [`without_removed_forwards`] or, by
/// `spellings`, [`with_removed_forwards_erased`] describes, beside the
/// callees whose calls dropped an argument.
fn removed_forwards_view<'a>(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
    spellings: Spellings,
) -> Option<(MirFunction, Vec<String>)> {
    if !calls_with_removed(&function.body, removed) {
        return None;
    }
    let mut view = function.clone();
    let original = function_register_reads(&mut view);
    let mut discounted = BTreeSet::new();
    drop_removed_arguments(
        &mut view.body,
        declarations,
        removed,
        spellings,
        &mut discounted,
    );
    if discounted.is_empty() {
        return None;
    }
    let callables = declarations.function(name).map_or_default(|declaration| {
        callable_parameter_slots(function, declaration.argument_binders())
    });
    erase_forward_chains(
        &mut view,
        declarations,
        &callables,
        &original,
        name == crate::mir::MODULE_INITIALIZER,
    );
    Some((view, discounted.into_iter().collect()))
}

/// Whether `block` or their regions call a callee `removed` names
/// parameters of, by a call, a resolved method call, or a subscript call.
fn calls_with_removed<'a>(
    block: &MirBlock,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
) -> bool {
    block.instrs.iter().any(|instruction| {
        let target = match &**instruction {
            MirInstr::Call { func, .. } => Some(func.0.as_str()),
            MirInstr::MethodCall { resolved, .. } => resolved.as_deref(),
            _ => instruction_subscript_call(instruction).map(|call| call.target.as_str()),
        };
        target.and_then(removed).is_some_and(|ids| !ids.is_empty())
            || instruction_regions(instruction)
                .into_iter()
                .any(|region| calls_with_removed(region, removed))
    })
}

/// Drop from each call in `block` and their regions the arguments of the
/// callee's removed parameters, their `instantiated_args` entries and
/// static receiver arguments as `spellings` says, adding each callee that
/// lost one to `discounted`.
fn drop_removed_arguments<'a>(
    block: &mut MirBlock,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
    spellings: Spellings,
    discounted: &mut BTreeSet<String>,
) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            drop_removed_arguments(region, declarations, removed, spellings, discounted);
        }
        if let Some(target) =
            drop_instruction_arguments(&mut instruction.instr, declarations, removed, spellings)
        {
            discounted.insert(target);
        }
    }
}

/// [`drop_removed_arguments`] of the one `instruction`, its regions aside:
/// the callee when it lost an argument.
fn drop_instruction_arguments<'a>(
    instruction: &mut MirInstr,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
    spellings: Spellings,
) -> Option<String> {
    if let Some(target) = drop_subscript_arguments(instruction, removed, spellings) {
        return Some(target);
    }
    let drop = spellings == Spellings::Drop;
    match instruction {
        MirInstr::Call {
            func,
            param_arg_regs,
            instantiated_args,
            receiver,
            ..
        } => {
            let callee = declarations.function(&func.0)?;
            let ids = removed(&func.0)?;
            let receiver = drop && drop_receiver_arguments(receiver, declarations, ids);
            let arguments = drop_arguments(
                &func.0,
                &callee.param_decls,
                ids,
                param_arg_regs,
                drop.then_some(instantiated_args),
            );
            (receiver || arguments.is_some()).then(|| func.0.to_string())
        }
        MirInstr::MethodCall {
            resolved: Some(target),
            param_arg_regs,
            param_decls,
            instantiated_args,
            ..
        } => {
            let ids = removed(target)?;
            let dropped = drop_arguments(
                target,
                param_decls,
                ids,
                param_arg_regs,
                drop.then_some(instantiated_args),
            )?;
            // The rewritten call declares no removed parameter either: a
            // self-recursive call's own declarations name the caller's
            // binders.
            if drop {
                for index in dropped.into_iter().rev() {
                    param_decls.remove(index);
                }
            }
            Some(target.to_string())
        }
        _ => None,
    }
}

/// Erase in a static call's spelled receiver `S[…]` the arguments of the
/// struct's parameters among the callee's removed `ids`, each to
/// `_REMOVED_ARG` as upstream's instance spells it, so the receiver keeps
/// one argument per binder; returns whether it erased one. A receiver that
/// does not spell every parameter of its struct is left whole.
fn drop_receiver_arguments(
    receiver: &mut Option<Ty>,
    declarations: &MirDeclarations,
    ids: &[ParamId],
) -> bool {
    let Some((name, arguments)) = receiver
        .as_ref()
        .and_then(|ty| ty.kind().as_non_simd_struct())
    else {
        return false;
    };
    let Some(decls) = declarations
        .structure(name)
        .map(|structure| structure.param_decls.as_slice())
        .filter(|decls| arguments.len() >= decls.len())
    else {
        return false;
    };
    let erased = |index: usize| {
        decls
            .get(index)
            .is_some_and(|decl| !decl.is_origin() && ids.contains(decl.id()))
    };
    if !(0..decls.len()).any(|index| erased(index) && !arguments[index].is_removed()) {
        return false;
    }
    let arguments = arguments
        .iter()
        .enumerate()
        .map(|(index, argument)| {
            if erased(index) {
                TyArg::value(CtValue::RemovedArg)
            } else {
                argument.clone()
            }
        })
        .collect();
    *receiver = Some(TyKind::Struct(name.clone(), arguments).into());
    true
}

/// Drop from a subscript call in `instruction` the arguments of its
/// accessor's removed parameters, and with them, as `spellings` says, their
/// entries in its application and parameter list, as a method call's;
/// returns the accessor when it dropped one.
///
/// An accessor that takes no runtime index (`__getitem_param__[i: Int]`)
/// gets its index only as the parameter argument, which the pin spells as
/// an attribute with no operand; so an index operand that held a dropped
/// argument names the receiver in the view, which the instruction reads
/// anyway, and the argument's register loses its last reader.
fn drop_subscript_arguments<'a>(
    instruction: &mut MirInstr,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
    spellings: Spellings,
) -> Option<String> {
    let (receiver, indexes, call) = match instruction {
        MirInstr::Index {
            base,
            index,
            call: Some(call),
            ..
        } => (*base, vec![index], &mut **call),
        MirInstr::MultiIndex {
            object,
            args,
            call: Some(call),
            ..
        } => (*object, index_operands(args), &mut **call),
        MirInstr::MultiSet {
            receiver,
            args,
            call,
            ..
        } => (*receiver, index_operands(args), &mut **call),
        _ => return None,
    };
    let ids = removed(&call.target)?;
    let carriers: Vec<Reg> = call
        .param_arg_regs
        .iter()
        .filter_map(|argument| argument.value)
        .collect();
    let dropped = drop_arguments(
        &call.target,
        &call.param_decls,
        ids,
        &mut call.param_arg_regs,
        (spellings == Spellings::Drop).then_some(&mut call.instantiated_args),
    )?;
    if spellings == Spellings::Drop {
        for index in dropped.into_iter().rev() {
            call.param_decls.remove(index);
        }
    }
    if call.arguments.is_empty() {
        let kept: Vec<Reg> = call
            .param_arg_regs
            .iter()
            .filter_map(|argument| argument.value)
            .collect();
        for index in indexes {
            if carriers.contains(index) && !kept.contains(index) {
                *index = receiver;
            }
        }
    }
    Some(call.target.to_string())
}

/// The index operands among a subscript's bracket arguments, mutably.
fn index_operands(args: &mut [MirSubscriptArg]) -> Vec<&mut Reg> {
    args.iter_mut()
        .map(|argument| match argument {
            MirSubscriptArg::Index(register) => register,
        })
        .collect()
}

/// Drop from one call of `target`, whose compile-time parameters are
/// `decls`, the arguments of its removed parameters `ids`, and their
/// entries in its `instantiated_args` when it has them; returns the indices
/// in `decls` of the parameters it dropped, when it dropped one. A removed
/// parameter's argument stays when the call omits a kept parameter whose
/// default reads it.
fn drop_arguments(
    target: &str,
    decls: &[ParamDecl],
    ids: &[ParamId],
    param_arg_regs: &mut [MirParamArg],
    instantiated_args: Option<&mut Vec<TyArg>>,
) -> Option<Vec<usize>> {
    let supplied: Vec<&ParamId> = supplied_parameter_arguments(decls, param_arg_regs)
        .into_iter()
        .map(|(decl, _)| decl.id())
        .collect();
    let mut defaulted = Walker::new(vec![target], &|_| None);
    for decl in decls
        .iter()
        .filter(|decl| !ids.contains(decl.id()) && !supplied.contains(&decl.id()))
    {
        match decl {
            ParamDecl::Type { default, .. } => defaulted.visit(default),
            ParamDecl::Value {
                default,
                callable_default,
                ..
            } => {
                defaulted.visit(default);
                defaulted.visit(callable_default);
            }
            ParamDecl::Origin { .. } => {}
        }
    }
    let dropped: Vec<usize> = decls
        .iter()
        .enumerate()
        .filter(|(_, decl)| {
            ids.contains(decl.id())
                && !defaulted.reads_all
                && !defaulted.slots.contains(&(0, decl.id().slot))
        })
        .map(|(index, _)| index)
        .collect();
    let arguments: Vec<usize> = supplied_parameter_arguments(decls, param_arg_regs)
        .into_iter()
        .filter(|(decl, _)| dropped.iter().any(|index| decls[*index].id() == decl.id()))
        .filter_map(|(_, argument)| {
            param_arg_regs
                .iter()
                .position(|candidate| std::ptr::eq(candidate, argument))
        })
        .collect();
    let mut changed = false;
    for index in arguments {
        let argument = &mut param_arg_regs[index];
        changed |= argument.value.take().is_some() | argument.expr.take().is_some();
    }
    // The solved arguments hold a value for every parameter of `decls`.
    if let Some(instantiated_args) = instantiated_args
        && instantiated_args.len() == decls.len()
    {
        for &index in dropped.iter().rev() {
            instantiated_args.remove(index);
            changed = true;
        }
    }
    changed.then_some(dropped)
}

/// Remove each instruction of `blocks` and their regions that `erasable`
/// accepts and that defines only unread results, adding them to `erased`.
///
/// An unread result of a loop or an `if` goes first, with its value in
/// every `break` or `yield` that defines it, as the canonicalizer's
/// `RemoveUnusedLoopResults` and `RemoveUnusedResults` drop it: each result
/// goes to `erased` and, beside the values that defined it, to `pruned`.
fn erase_unread(
    block: &mut MirBlock,
    erasable: &mut dyn FnMut(&MirInstr) -> bool,
    reads: &[u32],
    erased: &mut HashSet<u32>,
    pruned: &mut Vec<(Reg, Vec<Reg>)>,
) {
    block.instrs.retain_mut(|instruction| {
        prune_unread_results(instruction, reads, erased, pruned);
        for region in instruction_regions_mut(instruction) {
            erase_unread(region, erasable, reads, erased, pruned);
        }
        let mut results = Vec::new();
        instruction_result_regs(instruction, &mut results);
        let dead = !results.is_empty()
            && results
                .iter()
                .all(|reg| reads.get(reg.0 as usize) == Some(&0))
            && erasable(instruction);
        if dead {
            erased.extend(results.iter().map(|reg| reg.0));
        }
        !dead
    });
}

/// Drop each result of the loop or `if` `instruction` that nothing
/// `reads`, with its value in every `break` that leaves the loop or every
/// arm's `yield`, as [`erase_unread`] describes.
fn prune_unread_results(
    instruction: &mut MirInstr,
    reads: &[u32],
    erased: &mut HashSet<u32>,
    pruned: &mut Vec<(Reg, Vec<Reg>)>,
) {
    let unread = |results: &[Reg]| -> Vec<bool> {
        results
            .iter()
            .map(|reg| reads.get(reg.0 as usize) == Some(&0))
            .collect()
    };
    let mut defined: Vec<Vec<Reg>> = Vec::new();
    let mut take = |values: &mut Vec<Reg>, unused: &[bool]| {
        if values.len() != unused.len() {
            return;
        }
        defined.resize(unused.len(), Vec::new());
        let mut at = 0;
        values.retain(|value| {
            at += 1;
            if unused[at - 1] {
                defined[at - 1].push(*value);
            }
            !unused[at - 1]
        });
    };
    let (results, unused) = match instruction {
        MirInstr::Loop {
            label,
            results,
            body,
            ..
        } => {
            let unused = unread(results);
            if !unused.contains(&true) {
                return;
            }
            loop_breaks_mut(body, *label, &mut |values, _| take(values, &unused));
            (results, unused)
        }
        MirInstr::If {
            results,
            then,
            elifs,
            orelse,
            ..
        } => {
            let unused = unread(results);
            if !unused.contains(&true) {
                return;
            }
            let arms = std::iter::once(&mut **then)
                .chain(elifs.iter_mut().map(|elif| &mut elif.then))
                .chain(std::iter::once(&mut **orelse));
            for arm in arms {
                if let MirTerm::Yield(values) = &mut arm.term {
                    take(values, &unused);
                }
            }
            (results, unused)
        }
        _ => return,
    };
    defined.resize(unused.len(), Vec::new());
    let mut at = 0;
    results.retain(|result| {
        at += 1;
        if unused[at - 1] {
            erased.insert(result.0);
            pruned.push((*result, std::mem::take(&mut defined[at - 1])));
        }
        !unused[at - 1]
    });
}

/// The names of the value parameters among `candidates` whose slot the body
/// reads: any instruction naming the slot, but a drop or a declaration of a
/// slot whose type has no destructor to run or that a callable parameter
/// binds. A lowered body's slot is the allocation carrying its name, which
/// an instruction taking its address reads ([`allocation_reads`]).
///
/// Only a binder whose read takes a slot
/// ([`mojito_types::types::binder_read_takes_slot`]) has one; every other
/// value binder's read, a pack's included, is its parameter constant,
/// which the structural walk sees, so a slot that only shares its name is
/// no read.
fn slot_reads(function: &MirFunction, candidates: &[&ParamDecl]) -> HashSet<String> {
    let names = slot_binder_names(candidates);
    let slots: HashMap<VarId, &str> = function
        .var_names
        .iter()
        .enumerate()
        .filter_map(|(slot, name)| names.get(name.as_str()).map(|name| (slot as VarId, *name)))
        .collect();
    let mut reads = HashSet::new();
    if !names.is_empty() {
        allocation_reads(&function.body, &names, &mut HashMap::new(), &mut reads);
    }
    if !slots.is_empty() {
        let mut cx = SlotReads {
            function,
            slots: &slots,
            callables: callable_parameter_slots(function, candidates.iter().copied()),
            reads: &mut reads,
        };
        cx.block(&function.body);
    }
    reads
}

/// The names of the value binders among `candidates` whose read takes a
/// slot ([`mojito_types::types::binder_read_takes_slot`]).
fn slot_binder_names<'d>(candidates: &[&'d ParamDecl]) -> HashSet<&'d str> {
    candidates
        .iter()
        .filter(|decl| {
            matches!(decl, ParamDecl::Value { ty, .. }
                if mojito_types::types::binder_read_takes_slot(ty.kind()))
        })
        .map(|decl| decl.name().trim_start_matches('*'))
        .collect()
}

/// Add to `reads` the name of each allocation in `block` and its regions
/// named one of `names` that an instruction takes as an operand: a
/// lowered body's slot read, as [`slot_reads`] counts one.
fn allocation_reads(
    block: &MirBlock,
    names: &HashSet<&str>,
    allocations: &mut HashMap<u32, String>,
    reads: &mut HashSet<String>,
) {
    let mut operands = Vec::new();
    for instruction in &block.instrs {
        if let MirInstr::StackAllocation {
            dest,
            name: Some(name),
            ..
        } = &**instruction
            && names.contains(name.as_str())
        {
            allocations.insert(dest.0, name.clone());
        }
        operands.clear();
        // A lifetime marker reads nothing of its allocation.
        if crate::mir::lifetime_marker_values(instruction).is_none() {
            instruction_operand_regs(instruction, &mut operands);
        }
        reads.extend(
            operands
                .iter()
                .filter_map(|reg| allocations.get(&reg.0).cloned()),
        );
        for region in instruction_regions(instruction) {
            allocation_reads(region, names, allocations, reads);
        }
    }
}

/// A copy or move site: its value's type, the constructor it runs, and the
/// one it names, if it names one.
type LifecycleSite<'f> = (&'f Ty, &'static str, Option<&'f str>);

/// The type a copy or move `instruction` relocates, the lifecycle member
/// that runs on it, and the one it names: a copying or moving slot use, a
/// register copy or move, or a place move.
fn lifecycle_site<'f>(
    function: &'f MirFunction,
    instruction: &'f MirInstr,
) -> Option<LifecycleSite<'f>> {
    match instruction {
        MirInstr::UseVar {
            var,
            mode,
            constructor,
            ..
        } => function
            .var_tys
            .get(var)
            .zip(crate::mir::use_constructor_member(*mode))
            .map(|(ty, member)| (ty, member, constructor.as_deref())),
        MirInstr::CopyValue {
            dest, constructor, ..
        } => function
            .reg_types
            .get(&dest.0)
            .map(|ty| (ty, "__copyinit__", constructor.as_deref())),
        MirInstr::MoveValue {
            dest, constructor, ..
        } => function
            .reg_types
            .get(&dest.0)
            .map(|ty| (ty, "__moveinit__", constructor.as_deref())),
        MirInstr::MovePlace { place, .. } => {
            place_ty(function, place).map(|ty| (ty, "__moveinit__", None))
        }
        _ => None,
    }
}

/// The type of the storage `place` designates.
fn place_ty<'f>(function: &'f MirFunction, place: &'f MirPlace) -> Option<&'f Ty> {
    place.storage_ty(&function.var_tys)
}

struct SlotReads<'a> {
    function: &'a MirFunction,
    slots: &'a HashMap<VarId, &'a str>,
    callables: HashSet<VarId>,
    reads: &'a mut HashSet<String>,
}

impl SlotReads<'_> {
    fn block(&mut self, block: &MirBlock) {
        for instruction in &block.instrs {
            self.instruction(instruction);
            for region in instruction_regions(instruction) {
                self.block(region);
            }
        }
    }

    fn instruction(&mut self, instruction: &MirInstr) {
        match instruction {
            MirInstr::DropVar { var, .. }
            | MirInstr::ConsumeVar { var }
            | MirInstr::DeclareVar { var } => self.drops([*var]),
            _ => {
                for slot in instruction_slots(instruction) {
                    self.read(slot);
                }
            }
        }
    }

    /// Dropping a slot reads its value only when a destructor runs on it.
    fn drops(&mut self, slots: impl IntoIterator<Item = VarId>) {
        for slot in slots {
            if !self.callables.contains(&slot)
                && !self
                    .function
                    .var_tys
                    .get(&slot)
                    .is_some_and(has_no_destructor)
            {
                self.read(slot);
            }
        }
    }

    fn read(&mut self, slot: VarId) {
        if let Some(name) = self.slots.get(&slot) {
            self.reads.insert((*name).to_string());
        }
    }
}

/// The serializer [`unread_parameters`] walks a value with, looking for the
/// identities of the binders of `owners`.
struct Walker<'o, 'a, 'n> {
    owners: Vec<&'o str>,
    /// The functions whose nested (`f$…`) and lifted (`$comptime$f$…`)
    /// bodies a walked value may name.
    bodies: Vec<&'o str>,
    /// Each tuple variant the walk is inside: for a struct type, how many of
    /// its fields were walked and, under `layout`, what its layout reads of
    /// its arguments.
    variants: Vec<Option<StructFrame>>,
    /// The struct reads a `layout` walk consults.
    structs: Option<&'n StructReads<'n, 'a>>,
    /// Whether a struct type reads only the arguments its lowered layout
    /// reads, as upstream's walk over `LowerLIT`'s structural types does.
    layout: bool,
    /// What the struct whose arguments the next sequence holds reads of
    /// them, under `layout`.
    struct_arguments: Option<ArgumentReads>,
    /// Each sequence the walk is inside: for a struct's arguments under
    /// `layout`, what its layout reads and how many were walked.
    sequences: Vec<Option<(LayoutReads, usize)>>,
    /// How many struct arguments the walk is inside that their struct's
    /// layout does not read: a binder named there is no read.
    unread: usize,
    /// How many values the walk is inside that name their binders whole
    /// whatever a layout reads: a value argument, a dependent type, a
    /// projection.
    nominal: usize,
    /// The name of each struct variant the walk is inside.
    struct_variants: Vec<&'static str>,
    /// The name of each struct the walk is inside.
    records: Vec<&'static str>,
    /// Which arguments the application whose function the walk last visited
    /// passes for binders that lifted body kept, when it is one an owner's.
    lifted_arguments: Option<LayoutReads>,
    /// The removals of the nested bodies a walked value names.
    nested: &'n Removals<'a>,
    /// The removals of the members a call the walk reads names.
    callees: Option<&'n Removals<'a>>,
    /// The member callees whose removals a call read.
    member_callees: BTreeSet<String>,
    /// The binders a walked value names, as the index of their owner in
    /// `owners` and their slot.
    slots: BTreeSet<(usize, usize)>,
    /// The removals of each body nested in an owner that a walked value
    /// names: it reads every candidate they do not hold.
    nested_removals: Vec<&'a [ParamId]>,
    /// Whether a walked value names a body lifted from an owner or nested
    /// in one with no removals at hand, or holds a leaf no walk can see
    /// into, so that every parameter counts as read.
    reads_all: bool,
    /// The declarations a lifted body a walked value names is read from.
    declarations: Option<&'n MirDeclarations>,
    /// The lifted bodies a walked value names.
    lifted: BTreeSet<String>,
    /// The last leaf a walk visited.
    leaf: Leaf,
    /// Each tuple the walk is inside: its length, how many of its elements
    /// were walked, and the owner its first named.
    tuples: Vec<(usize, usize, Option<usize>)>,
    /// The reads each type walked so far makes: a type is a uniqued handle
    /// that many registers and slots share.
    types: HashMap<(Ty, bool), TypeReads<'a>>,
}

/// The binders, nested bodies' removals, opacity, and lifted bodies of one
/// walked type.
type TypeReads<'a> = (
    BTreeSet<(usize, usize)>,
    Vec<&'a [ParamId]>,
    bool,
    BTreeSet<String>,
);

/// A struct type the walk is inside: how many of its fields were walked,
/// and what its layout reads.
struct StructFrame {
    field: usize,
    reads: Option<ArgumentReads>,
}

/// What a walk reads of the arguments the next sequence holds: the
/// positions an application's lifted body kept, or the layout of the
/// struct they instantiate, which [`StructReads::argument_reads`] aligns
/// with the arguments once their count is known.
enum ArgumentReads {
    Positions(LayoutReads),
    Layout(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaf {
    Other,
    Owner(usize),
    Slot(u64),
}

impl<'o, 'a, 'n> Walker<'o, 'a, 'n> {
    fn new(owners: Vec<&'o str>, nested: &'n Removals<'a>) -> Self {
        Self {
            bodies: owners.clone(),
            owners,
            variants: Vec::new(),
            structs: None,
            layout: false,
            struct_arguments: None,
            sequences: Vec::new(),
            unread: 0,
            nominal: 0,
            struct_variants: Vec::new(),
            records: Vec::new(),
            lifted_arguments: None,
            nested,
            callees: None,
            member_callees: BTreeSet::new(),
            slots: BTreeSet::new(),
            nested_removals: Vec::new(),
            reads_all: false,
            declarations: None,
            lifted: BTreeSet::new(),
            leaf: Leaf::Other,
            tuples: Vec::new(),
            types: HashMap::new(),
        }
    }

    /// The declaration's signature: its runtime parameters, collectors,
    /// result, and error, as the walk's mode reads them, and whole its
    /// `where` clauses and each compile-time parameter's type and
    /// constraints. Not a compile-time parameter's default, nor a runtime
    /// one, which every call omitting it evaluates at the call
    /// ([`crate::mir::fill_omitted_arguments`]).
    fn signature(&mut self, declaration: &MirFunctionDeclaration) {
        for ty in declaration
            .value_types()
            .iter()
            .chain(&declaration.variadic)
            .chain(&declaration.kw_variadic)
            .chain(std::iter::once(&declaration.ret_ty))
            .chain(&declaration.error_ty)
        {
            self.ty(ty);
        }
        let layout = std::mem::replace(&mut self.layout, false);
        self.visit(&declaration.availability);
        for decl in declaration.argument_binders() {
            match decl {
                ParamDecl::Type {
                    callable_bound,
                    constraints,
                    ..
                } => {
                    if let Some(bound) = callable_bound {
                        self.ty(bound);
                    }
                    self.visit(constraints);
                }
                // A value pack's `ParameterList` names its own list
                // binder, which that is no read of: the two are kept or
                // removed together.
                ParamDecl::Value { constraints, .. } if decl.pack_list_ref().is_some() => {
                    if let Some(element) = decl.value_element_ty() {
                        self.ty(element);
                    }
                    self.visit(constraints);
                }
                ParamDecl::Value {
                    ty, constraints, ..
                } => {
                    self.ty(ty);
                    self.visit(constraints);
                }
                ParamDecl::Origin { .. } => {}
            }
        }
        self.layout = layout;
    }

    /// The body: its blocks, and the types of its slots and registers,
    /// the receiver's and collectors' among them; its declaration's
    /// [`Self::signature`] walks the rest of its signature.
    fn body(&mut self, function: &MirFunction) {
        self.visit(&function.body);
        // A slot no instruction names holds nothing the body reads.
        let mut named = HashSet::new();
        named_slots(&function.body, &mut named);
        let slots = function
            .var_tys
            .iter()
            .filter(|(slot, _)| (**slot as usize) < function.n_params || named.contains(*slot))
            .map(|(_, ty)| ty);
        for ty in slots.chain(function.reg_types.values()) {
            self.ty(ty);
        }
    }

    /// The reads the layout walk leaves out of `function`: each type value
    /// and compile-time condition its instructions hold, every type an
    /// instruction that runs a member reads or names, and the parts of a
    /// copied, moved, or dropped value's type its lifecycle member reads.
    fn nominal_reads(&mut self, function: &MirFunction, declarations: &MirDeclarations) {
        if self.structs.is_none() {
            return;
        }
        let layout = std::mem::replace(&mut self.layout, false);
        self.nominal_blocks(function, declarations, &function.body);
        let destroyed = destroyed_structs(function, &|name| {
            declarations
                .structure(name)
                .map(|structure| structure.fields.as_slice())
        });
        let named = destroyed.named.iter().map(|(ty, _)| ty);
        for ty in destroyed.structs.iter().chain(named) {
            if let Some(reads) = self.member_reads(ty, "__deinit__") {
                self.visit(&reads);
            }
        }
        self.layout = layout;
    }

    /// [`StructReads::member_reads`] of `ty`, where the method's `Self`
    /// (its struct spelled with no arguments) runs the member over the
    /// struct at its own parameters.
    fn member_reads(&self, ty: &Ty, member: &'static str) -> Option<Vec<TyArg>> {
        self.structs.map(|structs| structs.member_reads(ty, member))
    }

    fn nominal_blocks(
        &mut self,
        function: &MirFunction,
        declarations: &MirDeclarations,
        block: &MirBlock,
    ) {
        for instruction in &block.instrs {
            self.nominal_instruction(function, declarations, instruction);
            for region in instruction_regions(instruction) {
                self.nominal_blocks(function, declarations, region);
            }
        }
    }

    /// What `instruction` reads whole: a declared callee's parameter
    /// arguments, a constant, a compile-time condition or sequence, the
    /// lifecycle member a copy or a move runs, and, for an instruction that
    /// may run a member of a struct it names (a builtin such as `len`
    /// dispatches to its argument's `__len__`), the instruction and every
    /// type of its registers and slots. A method call's places only address
    /// the values it passes, so of each place only the type it designates
    /// (the projected receiver's, whose member runs) is read whole; its
    /// root and projections read their layout with the body. Drops are
    /// [`Self::nominal_reads`]'s. A memory op, a slot's or the stack
    /// allocation, GEP, load, store, or reference cast `lower-memory`
    /// writes, runs no member and reads its registers' layout alone.
    fn nominal_instruction(
        &mut self,
        function: &MirFunction,
        declarations: &MirDeclarations,
        instruction: &MirInstr,
    ) {
        if self.member_instruction(function, declarations, instruction) {
            return;
        }
        match instruction {
            MirInstr::Call {
                func,
                args,
                raises,
                receiver,
                param_arg_regs,
                instantiated_args,
                ..
            } if let Some(declaration) = declarations.function(&func.0) => {
                self.visit(raises);
                self.visit(receiver);
                self.visit(param_arg_regs);
                self.visit(instantiated_args);
                // A receiver operand 0 the call of a member its struct does
                // not declare passes (a trait's default) binds the callee's
                // `Self` whole, as upstream's call binds `_Self` to it.
                if let Some(value) = args
                    .first()
                    .filter(|_| crate::mir::passes_receiver(declaration))
                    .and_then(|recv| function.reg_types.get(&recv.0))
                {
                    self.visit(crate::mir::receiver_value_ty(value));
                }
            }
            MirInstr::Const { k, .. } => self.visit(k),
            MirInstr::PointerBitcast { dest, value }
                if function
                    .reg_types
                    .get(&dest.0)
                    .zip(function.reg_types.get(&value.0))
                    .is_some_and(|(to, from)| is_view_cast(to, from)) => {}
            MirInstr::ComptimeIf { values, .. } => self.visit(values),
            MirInstr::ComptimeFor { binder, source, .. } => {
                self.visit(binder);
                self.visit(source);
            }
            MirInstr::UseVar { .. }
            | MirInstr::CopyValue { .. }
            | MirInstr::MoveValue { .. }
            | MirInstr::MovePlace { .. } => {
                if let Some(reads) = lifecycle_site(function, instruction)
                    .and_then(|(ty, member, _)| self.member_reads(ty, member))
                {
                    self.visit(&reads);
                }
            }
            MirInstr::UnOp { raises: None, .. }
            | MirInstr::BinOp {
                resolved: None,
                raises: None,
                ..
            }
            | MirInstr::EstablishLoans { .. }
            | MirInstr::InvalidateInteriors { .. }
            | MirInstr::MakeRef { .. }
            | MirInstr::ReadRef { .. }
            | MirInstr::Rebind { .. }
            | MirInstr::WriteRef { .. }
            | MirInstr::KeepAlive { .. }
            | MirInstr::DeclareVar { .. }
            | MirInstr::DefVar { .. }
            | MirInstr::GetField { .. }
            | MirInstr::Store { .. }
            | MirInstr::StoreRef { .. }
            | MirInstr::LoadPlace { .. }
            | MirInstr::MakeTuple { .. }
            | MirInstr::MakeStruct { .. }
            | MirInstr::MarkInitialized { .. }
            | MirInstr::MarkDestroyed { .. }
            | MirInstr::DropVar { .. }
            | MirInstr::DropPlace { .. }
            | MirInstr::Drop { .. }
            | MirInstr::PointerStorageDestroy { .. }
            | MirInstr::ConsumeVar { .. }
            | MirInstr::StackAllocation { .. }
            | MirInstr::StackAllocLifetimeStart { .. }
            | MirInstr::StackAllocLifetimeEnd { .. }
            | MirInstr::StructGep { .. }
            | MirInstr::PointerConvert { .. }
            | MirInstr::VariantBitcast { .. }
            | MirInstr::VariantDiscrGep { .. }
            | MirInstr::PopLoad { .. }
            | MirInstr::PopStore { .. }
            | MirInstr::If { .. }
            | MirInstr::Loop { .. }
            | MirInstr::Try { .. } => {}
            _ => self.dispatching_instruction(function, instruction),
        }
    }

    /// Whether `instruction` calls a member it names as upstream's call does
    /// ([`Self::member_call`]), which it then has read: a resolved method
    /// call, a subscript call, a resolved operator, or an iteration step.
    fn member_instruction(
        &mut self,
        function: &MirFunction,
        declarations: &MirDeclarations,
        instruction: &MirInstr,
    ) -> bool {
        let register = |reg: &Reg| function.reg_types.get(&reg.0);
        match instruction {
            MirInstr::Call {
                func,
                dest,
                args,
                raises,
                param_arg_regs,
                instantiated_args,
                ..
            } => {
                let parts = (raises, param_arg_regs, instantiated_args);
                let own_recorded =
                    |own: &[&ParamDecl]| own.is_empty() || instantiated_args.len() >= own.len();
                // A call of a method passes its receiver as operand 0.
                let receiver = args
                    .first()
                    .and_then(register)
                    .map(crate::mir::receiver_value_ty);
                self.constructor_call(declarations, &func.0, register(dest), &parts, own_recorded)
                    || self.destructor_call(declarations, &func.0, receiver, &parts, own_recorded)
                    || (declarations
                        .function(&func.0)
                        .is_some_and(crate::mir::passes_receiver)
                        && self.member_call(declarations, &func.0, receiver, &parts, own_recorded))
            }
            MirInstr::MethodCall {
                resolved: Some(callee),
                raises,
                param_arg_regs,
                instantiated_args,
                ..
            } => self.member_call(
                declarations,
                callee,
                member_receiver_ty(function, instruction),
                &(raises, param_arg_regs, instantiated_args),
                |own| own.is_empty() || instantiated_args.len() >= own.len(),
            ),
            MirInstr::BinOp {
                resolved: Some(callee),
                raises,
                ..
            } => self.member_call(
                declarations,
                callee,
                member_receiver_ty(function, instruction),
                raises,
                |own: &[&ParamDecl]| own.is_empty(),
            ),
            _ => {
                let Some(call) = instruction_subscript_call(instruction) else {
                    return false;
                };
                let receiver = member_receiver_ty(function, instruction);
                let supplied: Vec<&ParamId> =
                    supplied_parameter_arguments(&call.param_decls, &call.param_arg_regs)
                        .into_iter()
                        .map(|(decl, _)| decl.id())
                        .collect();
                self.member_call(
                    declarations,
                    &call.target,
                    receiver,
                    &(&call.raises, &call.param_arg_regs),
                    |own| own.iter().all(|decl| supplied.contains(&decl.id())),
                )
            }
        }
    }

    /// Read a call of `callee` as the copy or move it lowers when it is the
    /// copy or move constructor the member table of `constructed`, its
    /// result's type, records: the constructed value's arguments at the
    /// struct parameters the constructor kept ([`Self::member_call`]), or,
    /// with its removals not at hand, what the member reads and the call's
    /// own `parts` whole. Returns whether it is one.
    fn constructor_call<T: Serialize + ?Sized>(
        &mut self,
        declarations: &MirDeclarations,
        callee: &str,
        constructed: Option<&Ty>,
        parts: &T,
        own_recorded: impl FnOnce(&[&ParamDecl]) -> bool,
    ) -> bool {
        if !is_lifecycle_constructor_call(declarations, callee, constructed) {
            return false;
        }
        if !self.member_call(declarations, callee, constructed, parts, own_recorded) {
            let member = if mojito_symbol::symbol::lifecycle_constructor(callee)
                .is_some_and(|(_, member)| member == "__moveinit__")
            {
                "__moveinit__"
            } else {
                "__copyinit__"
            };
            if let Some(reads) = constructed.and_then(|ty| self.member_reads(ty, member)) {
                self.visit(&reads);
            }
            self.visit(parts);
        }
        true
    }

    /// Read a call of `callee` as the drop it lowers when it is the
    /// destructor the member table of `dying`, its receiver's value type,
    /// records: the value's arguments at the struct parameters the
    /// destructor kept ([`Self::member_call`]), or, with its removals not
    /// at hand, what it reads and the call's own `parts` whole. Returns
    /// whether it is one.
    fn destructor_call<T: Serialize + ?Sized>(
        &mut self,
        declarations: &MirDeclarations,
        callee: &str,
        dying: Option<&Ty>,
        parts: &T,
        own_recorded: impl FnOnce(&[&ParamDecl]) -> bool,
    ) -> bool {
        let Some(dying) =
            dying.filter(|dying| declarations.struct_member(dying, "__deinit__") == Some(callee))
        else {
            return false;
        };
        if !self.member_call(declarations, callee, Some(dying), parts, own_recorded) {
            if let Some(reads) = self.member_reads(dying, "__deinit__") {
                self.visit(&reads);
            }
            self.visit(parts);
        }
        true
    }

    /// Read a call of the member `callee` on a value of type `receiver` as
    /// upstream's call, which passes the member's parameters as values,
    /// reads: the receiver's arguments at the struct parameters the member
    /// kept, and the call's own `parts`, each whole. Its operands and
    /// result read their layout with the body. `own_recorded` judges
    /// whether the call records the member's kept own parameters.
    ///
    /// Returns `false`, reading nothing, when the member's removals are not
    /// at hand, the receiver does not spell every parameter of the member's
    /// struct (a trait dispatch, a variadic struct), or the call does not
    /// record the member's own parameters.
    fn member_call<T: Serialize + ?Sized>(
        &mut self,
        declarations: &MirDeclarations,
        callee: &str,
        receiver: Option<&Ty>,
        parts: &T,
        own_recorded: impl FnOnce(&[&ParamDecl]) -> bool,
    ) -> bool {
        let Some(removed) = self.callees.and_then(|callees| callees(callee)) else {
            return false;
        };
        let Some(receiver) = receiver.map(|receiver| match receiver.kind() {
            TyKind::Ref(reference) => &reference.referent,
            _ => receiver,
        }) else {
            return false;
        };
        let Some((name, arguments)) = receiver.kind().as_non_simd_struct() else {
            return false;
        };
        let Some(decls) = mojito_symbol::symbol::split_method_symbol(callee)
            .filter(|(owner, _)| owner == name)
            .and_then(|_| declarations.structure(name))
            .map(|structure| structure.param_decls.as_slice())
            .filter(|decls| decls.len() == arguments.len())
        else {
            return false;
        };
        let own: Vec<&ParamDecl> = declarations.function(callee).map_or_default(|declaration| {
            declaration
                .argument_binders()
                .filter(|decl| {
                    mojito_symbol::symbol::owns_binder(callee, &decl.id().owner)
                        && !removed.contains(decl.id())
                })
                .collect()
        });
        if !own_recorded(&own) {
            return false;
        }
        for (decl, argument) in decls.iter().zip(arguments) {
            if !removed.contains(decl.id()) {
                self.visit(argument);
            }
        }
        self.visit(parts);
        self.member_callees.insert(callee.to_string());
        true
    }

    /// The reads of an instruction that may run a member of a struct it
    /// names: the instruction and every type of its registers and slots.
    /// A place only addresses the value it passes, so of each place only
    /// the type it designates (the projected value's, whose member runs) is
    /// read whole, and the slots it is rooted at are no read; its root and
    /// projections read their layout with the body.
    fn dispatching_instruction(&mut self, function: &MirFunction, instruction: &MirInstr) {
        let mut dispatched = instruction.clone();
        let mut addressed = Vec::new();
        for place in instruction_places_mut(&mut dispatched) {
            addressed.extend([Some(place.root), place.through]);
            let place = std::mem::replace(place, MirPlace::root(place.root, None));
            match &place.ty {
                Some(ty) => self.ty(ty),
                None => self.visit(&place),
            }
        }
        self.visit(&dispatched);
        let mut registers = Vec::new();
        instruction_operand_regs(instruction, &mut registers);
        instruction_result_regs(instruction, &mut registers);
        for register in registers {
            if let Some(ty) = function.reg_types.get(&register.0) {
                self.ty(ty);
            }
        }
        let mut slots = instruction_slots(instruction);
        for slot in addressed.into_iter().flatten() {
            if let Some(position) = slots.iter().position(|named| *named == slot) {
                slots.swap_remove(position);
            }
        }
        for slot in slots {
            if let Some(ty) = function.var_tys.get(&slot) {
                self.ty(ty);
            }
        }
    }

    fn ty(&mut self, ty: &Ty) {
        let key = (ty.clone(), self.layout);
        if !self.types.contains_key(&key) {
            let mut walker = Walker::new(self.owners.clone(), self.nested);
            walker.bodies.clone_from(&self.bodies);
            walker.structs = self.structs;
            walker.declarations = self.declarations;
            walker.layout = self.layout;
            walker.visit(ty);
            self.types.insert(
                key.clone(),
                (
                    walker.slots,
                    walker.nested_removals,
                    walker.reads_all,
                    walker.lifted,
                ),
            );
        }
        let (slots, nested_removals, reads_all, lifted) = &self.types[&key];
        self.slots.extend(slots);
        self.nested_removals.extend(nested_removals);
        self.reads_all |= reads_all;
        self.lifted.extend(lifted.iter().cloned());
    }

    /// Walk `value`. A leaf that encodes only in its compilation's context
    /// (a binding owner, a source location) names no binder, and its
    /// siblings are still walked; a value serde cannot encode at all (an
    /// unbound parameter hole) may name anything.
    fn visit<T: Serialize + ?Sized>(&mut self, value: &T) {
        let depth = self.tuples.len();
        let variants = self.variants.len();
        let sequences = self.sequences.len();
        let struct_variants = self.struct_variants.len();
        let records = self.records.len();
        let (unread, nominal) = (self.unread, self.nominal);
        if let Err(Unwalkable(opaque)) = value.serialize(&mut *self) {
            self.reads_all |= opaque;
        }
        self.tuples.truncate(depth);
        self.variants.truncate(variants);
        self.sequences.truncate(sequences);
        self.struct_variants.truncate(struct_variants);
        self.records.truncate(records);
        (self.unread, self.nominal) = (unread, nominal);
    }

    fn string(&mut self, value: &str) {
        let layout = (self.layout && self.nominal == 0 && self.unread == 0)
            .then_some(self.structs)
            .flatten();
        if let Some(Some(frame)) = self.variants.last_mut()
            && frame.field == 0
        {
            frame.reads = layout.map(|_| ArgumentReads::Layout(value.to_string()));
        }
        // A body's clone without its unused arguments is the body, not
        // one nested in it.
        let owned = |name: &str| {
            let name = mojito_symbol::symbol::removed_argument_generator(name);
            self.bodies.iter().any(|owner| {
                name.strip_prefix(owner)
                    .is_some_and(|rest| rest.starts_with('$'))
            })
        };
        match value
            .strip_prefix("$comptime$")
            .or_else(|| value.strip_prefix("$default$"))
        {
            Some(lifted) => {
                if owned(lifted) {
                    self.lifted_reads(value);
                    self.lifted_arguments = self.lifted_kept_positions(value);
                }
                self.lifted.insert(value.to_string());
            }
            None if owned(value) => match (self.nested)(value) {
                Some(removed) => self.nested_removals.push(removed),
                None => self.reads_all = true,
            },
            None => self.sibling_reads(value),
        }
        self.leaf = self
            .owners
            .iter()
            .position(|owner| *owner == value)
            .map_or(Leaf::Other, Leaf::Owner);
    }

    /// The binders of an owner the body `name`, nested in a declaration
    /// that encloses the function rather than in the function itself,
    /// keeps: those of its binder scope ([`candidate_parameters`]) that its
    /// removals do not hold, or all of them when they are not at hand. A
    /// sibling declared in the same `comptime for` is a generator over the
    /// loop's binder as the function is, so a call of it reads the binder
    /// when the sibling kept it, as upstream's lifted closure reads the
    /// generator it calls with that generator's unused parameters removed.
    fn sibling_reads(&mut self, name: &str) {
        let Some((declarations, declaration)) = self.declarations.and_then(|declarations| {
            declarations
                .function(name)
                .filter(|declaration| declaration.enclosing.is_some())
                .map(|declaration| (declarations, declaration))
        }) else {
            return;
        };
        let removed = (self.nested)(name).unwrap_or_default();
        for id in candidate_parameters(name, declaration, declarations)
            .into_iter()
            .map(ParamDecl::id)
            .filter(|id| !removed.contains(id))
        {
            if let Some(owner) = self.owners.iter().position(|owner| **owner == *id.owner) {
                self.slots.insert((owner, id.slot));
            }
        }
    }

    /// The binders of an owner the lifted body `name` declares and its
    /// removals keep: every one it declares when they are not at hand, as
    /// a lifted body reads no binder it does not declare, and every
    /// parameter when its declaration is not either.
    fn lifted_reads(&mut self, name: &str) {
        let Some(declaration) = self
            .declarations
            .and_then(|declarations| declarations.function(name))
        else {
            self.reads_all = true;
            return;
        };
        let removed = (self.nested)(name).unwrap_or_default();
        for id in declaration
            .argument_binders()
            .map(ParamDecl::id)
            .filter(|id| !removed.contains(id))
        {
            if let Some(owner) = self.owners.iter().position(|owner| **owner == *id.owner) {
                self.slots.insert((owner, id.slot));
            }
        }
    }

    /// The positions of the binders the lifted body `name` declares that its
    /// removals keep, when they are at hand: an application of it passes
    /// its binders' arguments in declaration order, and one for a removed
    /// binder is no read, as upstream's `RemoveUnusedParams` rewrote the
    /// application without it.
    fn lifted_kept_positions(&self, name: &str) -> Option<LayoutReads> {
        let removed = (self.nested)(name)?;
        let declaration = self.declarations?.function(name)?;
        Some(LayoutReads::Positions(
            declaration
                .argument_binders()
                .enumerate()
                .filter(|(_, decl)| !removed.contains(decl.id()))
                .map(|(position, _)| position)
                .collect(),
        ))
    }

    /// Walk the field `key` of the record `record`: a reference's
    /// `mutability` (a `!lit.ref`'s, a reference pack's, a closure storage
    /// field's) is no read of the `mut=` binder it names, as its origin is
    /// none, since both erase from the layout.
    fn mutability_field<T: Serialize + ?Sized>(
        &mut self,
        record: Option<&str>,
        key: &str,
        value: &T,
    ) {
        let unread = usize::from(
            key == "mutability"
                && matches!(record, Some("RefTy" | "LitRefPack" | "StorageReference")),
        );
        self.unread += unread;
        self.visit(value);
        self.unread -= unread;
    }

    fn element<T: Serialize + ?Sized>(&mut self, value: &T) {
        self.leaf = Leaf::Other;
        self.visit(value);
        if let Some((length, index, owner)) = self.tuples.last_mut() {
            if *length == 2 {
                match (*index, self.leaf) {
                    (0, Leaf::Owner(named)) => *owner = Some(named),
                    (1, Leaf::Slot(slot))
                        if let Some(named) = *owner
                            && self.unread == 0 =>
                    {
                        self.slots.insert((named, slot as usize));
                    }
                    _ => {}
                }
            }
            *index += 1;
        }
    }

    const fn compound(&mut self) -> &mut Self {
        self.leaf = Leaf::Other;
        self
    }
}

/// A value the walk could not encode: `true` when no context would encode
/// it, `false` for a leaf only its compilation's context encodes.
#[derive(Debug)]
struct Unwalkable(bool);

impl fmt::Display for Unwalkable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a value the parameter-use walk cannot encode")
    }
}

impl std::error::Error for Unwalkable {}

impl ser::Error for Unwalkable {
    fn custom<T: fmt::Display>(message: T) -> Self {
        // serde's own refusal of a skipped variant, as against a leaf's
        // refusal outside its context.
        Self(message.to_string().contains("cannot be serialized"))
    }
}

impl ser::Serializer for &mut Walker<'_, '_, '_> {
    type Ok = ();
    type Error = Unwalkable;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    fn serialize_str(self, value: &str) -> Result<(), Unwalkable> {
        self.string(value);
        Ok(())
    }

    fn serialize_u64(self, value: u64) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Slot(value);
        Ok(())
    }

    fn serialize_bool(self, _: bool) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_i8(self, _: i8) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_i16(self, _: i16) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_i32(self, _: i32) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_i64(self, _: i64) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_i128(self, _: i128) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_u8(self, _: u8) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_u16(self, _: u16) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_u32(self, _: u32) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_u128(self, _: u128) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_f32(self, _: f32) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_f64(self, _: f64) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_char(self, _: char) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_bytes(self, _: &[u8]) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_none(self) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Unwalkable> {
        self.visit(value);
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_unit(self) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_unit_struct(self, _: &'static str) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<(), Unwalkable> {
        self.visit(value);
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), Unwalkable> {
        // A value argument and a dependent type name their binders whole.
        let nominal = usize::from(matches!(variant, "Val" | "Dependent"));
        self.nominal += nominal;
        self.visit(value);
        self.nominal -= nominal;
        self.leaf = Leaf::Other;
        Ok(())
    }

    fn serialize_seq(self, length: Option<usize>) -> Result<Self, Unwalkable> {
        let arguments = self.struct_arguments.take().map(|reads| match reads {
            ArgumentReads::Positions(reads) => reads,
            ArgumentReads::Layout(name) => self
                .structs
                .zip(length)
                .map_or(LayoutReads::All, |(structs, length)| {
                    structs.argument_reads(&name, length)
                }),
        });
        self.sequences
            .push(arguments.map(|arguments| (arguments, 0)));
        Ok(self.compound())
    }

    fn serialize_tuple(self, length: usize) -> Result<Self, Unwalkable> {
        self.tuples.push((length, 0, None));
        Ok(self.compound())
    }

    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self, Unwalkable> {
        Ok(self.compound())
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        _: usize,
    ) -> Result<Self, Unwalkable> {
        self.variants
            .push((variant == "Struct").then_some(StructFrame {
                field: 0,
                reads: None,
            }));
        Ok(self.compound())
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Self, Unwalkable> {
        Ok(self.compound())
    }

    fn serialize_struct(self, name: &'static str, _: usize) -> Result<Self, Unwalkable> {
        self.records.push(name);
        Ok(self.compound())
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        _: usize,
    ) -> Result<Self, Unwalkable> {
        // A projection off a type names its binders whole.
        self.nominal += usize::from(variant == "Assoc");
        self.struct_variants.push(variant);
        Ok(self.compound())
    }
}

impl ser::SerializeSeq for &mut Walker<'_, '_, '_> {
    type Ok = ();
    type Error = Unwalkable;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Unwalkable> {
        let unread = match self.sequences.last_mut() {
            Some(Some((reads, position))) => {
                *position += 1;
                usize::from(!reads.reads(*position - 1))
            }
            _ => 0,
        };
        self.unread += unread;
        self.visit(value);
        self.unread -= unread;
        Ok(())
    }

    fn end(self) -> Result<(), Unwalkable> {
        self.sequences.pop();
        self.leaf = Leaf::Other;
        Ok(())
    }
}

impl ser::SerializeTuple for &mut Walker<'_, '_, '_> {
    type Ok = ();
    type Error = Unwalkable;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Unwalkable> {
        self.element(value);
        Ok(())
    }

    fn end(self) -> Result<(), Unwalkable> {
        self.tuples.pop();
        self.leaf = Leaf::Other;
        Ok(())
    }
}

impl ser::SerializeTupleStruct for &mut Walker<'_, '_, '_> {
    type Ok = ();
    type Error = Unwalkable;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Unwalkable> {
        self.visit(value);
        Ok(())
    }

    fn end(self) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }
}

impl ser::SerializeTupleVariant for &mut Walker<'_, '_, '_> {
    type Ok = ();
    type Error = Unwalkable;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Unwalkable> {
        if let Some(Some(frame)) = self.variants.last_mut()
            && frame.field == 1
        {
            self.struct_arguments = frame.reads.take();
        }
        self.visit(value);
        self.struct_arguments = None;
        if let Some(Some(frame)) = self.variants.last_mut() {
            frame.field += 1;
        }
        Ok(())
    }

    fn end(self) -> Result<(), Unwalkable> {
        self.variants.pop();
        self.leaf = Leaf::Other;
        Ok(())
    }
}

impl ser::SerializeMap for &mut Walker<'_, '_, '_> {
    type Ok = ();
    type Error = Unwalkable;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Unwalkable> {
        self.visit(key);
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Unwalkable> {
        self.visit(value);
        Ok(())
    }

    fn end(self) -> Result<(), Unwalkable> {
        self.leaf = Leaf::Other;
        Ok(())
    }
}

impl ser::SerializeStruct for &mut Walker<'_, '_, '_> {
    type Ok = ();
    type Error = Unwalkable;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Unwalkable> {
        let record = self.records.last().copied();
        self.mutability_field(record, key, value);
        Ok(())
    }

    fn end(self) -> Result<(), Unwalkable> {
        self.records.pop();
        self.leaf = Leaf::Other;
        Ok(())
    }
}

impl ser::SerializeStructVariant for &mut Walker<'_, '_, '_> {
    type Ok = ();
    type Error = Unwalkable;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Unwalkable> {
        // An application's arguments for binders the lifted body it applies
        // removed are no read.
        if self.struct_variants.last() == Some(&"Apply") {
            match key {
                "function" => self.lifted_arguments = None,
                "args" => {
                    self.struct_arguments =
                        self.lifted_arguments.take().map(ArgumentReads::Positions);
                }
                _ => {}
            }
        }
        let record = self.struct_variants.last().copied();
        self.mutability_field(record, key, value);
        Ok(())
    }

    fn end(self) -> Result<(), Unwalkable> {
        if self.struct_variants.pop() == Some("Assoc") {
            self.nominal -= 1;
        }
        self.leaf = Leaf::Other;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{Const, MirTerm, SpanTable};
    use mojito_common::token::SourceSpan;

    /// A lowered body storing a constant into an allocation, whose address
    /// a `pointer.convert` takes, and returning `ret`.
    fn stored_constant(ret: Option<MirInstr>) -> MirFunction {
        let pointer = Ty::kgen_pointer(Ty::int(), mojito_types::types::AddressSpaceSlot::GENERIC);
        let mut instrs = vec![
            MirInstr::Const {
                dest: Reg(0),
                k: Const::Int(11),
            },
            MirInstr::StackAllocation {
                dest: Reg(1),
                name: None,
            },
            MirInstr::PopStore {
                value: Reg(0),
                pointer: Reg(1),
            },
            MirInstr::PointerConvert {
                dest: Reg(2),
                value: Reg(1),
            },
        ];
        let term = MirTerm::Return(ret.as_ref().map(|_| Reg(3)));
        instrs.extend(ret);
        MirFunction {
            n_regs: 4,
            reg_types: HashMap::from([
                (0, Ty::int()),
                (1, pointer.clone()),
                (2, pointer),
                (3, Ty::int()),
            ]),
            spans: SpanTable(
                (0..4)
                    .map(|reg| {
                        (
                            reg,
                            (
                                SourceSpan::new(None, (reg as usize, reg as usize + 1)),
                                None,
                            ),
                        )
                    })
                    .collect(),
            ),
            body: MirBlock {
                instrs: crate::mir::unlocated(instrs),
                term,
            },
            ..MirFunction::default()
        }
    }

    fn erase(function: &mut MirFunction, module_scope: bool) -> HashSet<u32> {
        let original = function_register_reads(function);
        erase_forward_chains(
            function,
            &MirDeclarations::default(),
            &HashSet::new(),
            &original,
            module_scope,
        )
    }

    #[test]
    fn an_allocation_only_stored_to_goes_with_its_stored_value() {
        let mut function = stored_constant(None);
        let erased = erase(&mut function, false);
        assert!(function.body.instrs.is_empty());
        assert_eq!(erased, HashSet::from([0, 1, 2]));
    }

    #[test]
    fn a_loaded_allocation_and_a_module_binding_stay() {
        let mut loaded = stored_constant(Some(MirInstr::PopLoad {
            dest: Reg(3),
            pointer: Reg(1),
        }));
        erase(&mut loaded, false);
        assert_eq!(loaded.body.instrs.len(), 4);
        let mut module = stored_constant(None);
        erase(&mut module, true);
        assert_eq!(module.body.instrs.len(), 3);
    }

    #[test]
    fn an_erased_definition_takes_its_span() {
        let mut function = stored_constant(None);
        erase(&mut function, false);
        assert!(function.spans.0.is_empty());
    }

    #[test]
    fn a_defined_register_keeps_its_span() {
        let mut loaded = stored_constant(Some(MirInstr::PopLoad {
            dest: Reg(3),
            pointer: Reg(1),
        }));
        erase(&mut loaded, false);
        let kept: BTreeSet<u32> = loaded.spans.0.keys().copied().collect();
        assert_eq!(kept, BTreeSet::from([0, 1, 3]));
        let mut module = stored_constant(None);
        erase(&mut module, true);
        let kept: BTreeSet<u32> = module.spans.0.keys().copied().collect();
        assert_eq!(kept, BTreeSet::from([0, 1]));
    }
}
