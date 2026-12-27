//! Which compile-time parameters a function reads: the walk upstream's
//! `RemoveUnusedParams` takes over every attribute and type a generator's
//! ops hold.
//!
//! A binder is named by its identity wherever a value refers to one: a type
//! parameter, a dependent type, a parameter expression, a call's parameter
//! arguments. So the walk is structural, after MLIR's `AttrTypeWalker`: it
//! visits a value's serialized form, and a `(owner, slot)` pair spelling one
//! of the function's binders is a read of it. A pair that only happens to
//! spell one counts too, which keeps a parameter and never drops one.
//!
//! [`ParameterReads`] is one function's census. Its caller hands it the values
//! of the body one by one, by their lowered layout or whole, and the calls and
//! lifecycle sites that read only what their members kept:
//! `remove-unused-params` off its ops. [`LiftedBodies`] is the same walk
//! collecting the bodies lifted from a function that its values name, and
//! [`drop_arguments`] and [`drop_receiver_arguments`] are what a call loses
//! for its callee's removed parameters.

use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_types::ct::CtValue;
use mojito_types::param_expr::ParamId;
use mojito_types::types::{ParamDecl, Ty, TyArg, TyKind};
use serde::Serialize;
use serde::ser;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;

use pliron::result;
use pliron::r#type::TypeHandle;

use crate::parameter_rules::{
    Removals, UnreadParameters, is_lifecycle_constructor_call, method_owner_params, method_struct,
    supplied_parameter_arguments,
};
use crate::struct_reads::{LayoutReads, StructReads};
use crate::types::{ExportContext, export_ty_args, import_type};
use crate::value::CallParamArg;

/// One census of a function's compile-time parameters in progress.
///
/// A reader of the body drives it value by value: the walk over the
/// signature is done, and the body's values are read as they are handed
/// over.
///
/// A value is read by its lowered layout ([`Self::layout`]), as every
/// instruction and register type of a body is, or whole ([`Self::whole`]),
/// where upstream's IR keeps a type nominal.
pub struct ParameterReads<'d, 'a> {
    walker: Walker<'d, 'a, 'd>,
    candidates: Vec<&'d ParamDecl>,
    declarations: &'d Declarations,
}

impl<'d, 'a> ParameterReads<'d, 'a> {
    /// The census of `name`, so declared, its signature read; `None` when
    /// it has no candidate parameters ([the module docs](self)). A nested
    /// or lifted body a value names reads what `nested` answers it kept,
    /// and a member call what `callees` answers its member kept, as
    /// `structs`, built with the same `callees` and beside what exporting
    /// its answers interns into, answers a lifecycle member's reads.
    pub fn new(
        name: &'d str,
        declaration: &'d FunctionDeclaration,
        declarations: &'d Declarations,
        structs: (&'d StructReads<'d, 'a>, &'d ExportContext),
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
    ///
    /// # Errors
    ///
    /// A read argument that does not export.
    pub fn member(&mut self, ty: TypeHandle, member: &'static str) -> result::Result<()> {
        self.walker.layout = false;
        self.walker.member_reads(ty, member)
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
    ///
    /// # Errors
    ///
    /// As [`Self::member`].
    pub fn constructor_call<T: Serialize + ?Sized>(
        &mut self,
        callee: &str,
        constructed: Option<&Ty>,
        parts: &T,
        own_recorded: impl FnOnce(&[&ParamDecl]) -> bool,
    ) -> result::Result<bool> {
        self.walker.layout = false;
        let declarations = self.declarations;
        self.walker
            .constructor_call(declarations, callee, constructed, parts, own_recorded)
    }

    /// Read a call of `callee` on a receiver whose value type is `dying`
    /// as the drop it lowers when it is the destructor the struct's member
    /// table records, with its own `parts`: whether it is one.
    /// `own_recorded` is as [`Self::member_call`]'s.
    ///
    /// # Errors
    ///
    /// As [`Self::member`].
    pub fn destructor_call<T: Serialize + ?Sized>(
        &mut self,
        callee: &str,
        dying: Option<&Ty>,
        parts: &T,
        own_recorded: impl FnOnce(&[&ParamDecl]) -> bool,
    ) -> result::Result<bool> {
        self.walker.layout = false;
        let declarations = self.declarations;
        self.walker
            .destructor_call(declarations, callee, dying, parts, own_recorded)
    }

    /// Read the `__deinit__` of each of `structs`, those the values the body
    /// tears down reach ([`destroyed_by`](crate::lifecycle_rules::destroyed_by)).
    ///
    /// # Errors
    ///
    /// As [`Self::member`].
    pub fn destroyed(&mut self, structs: &[TypeHandle]) -> result::Result<()> {
        structs
            .iter()
            .try_for_each(|ty| self.member(*ty, "__deinit__"))
    }

    /// The parameters the census may answer unread.
    pub fn candidates(&self) -> &[&'d ParamDecl] {
        &self.candidates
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
        member_callees.extend(
            walker
                .structs
                .iter()
                .flat_map(|(structs, _)| structs.consulted()),
        );
        UnreadParameters {
            params: unread,
            member_callees,
        }
    }
}

/// The bodies lifted from a function that its values name
/// (`$comptime$f$…`, `$default$f$…`), of which [`ParameterReads`] reads the
/// binders each kept.
pub struct LiftedBodies<'d> {
    walker: Walker<'d, 'static, 'd>,
}

impl LiftedBodies<'_> {
    /// None named yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            walker: Walker::new(Vec::new(), &|_| None),
        }
    }

    /// Collect those `declaration`'s signature names.
    pub fn signature(&mut self, declaration: &FunctionDeclaration) {
        self.walker.signature(declaration);
    }

    /// Collect those `value` names.
    pub fn value<T: Serialize + ?Sized>(&mut self, value: &T) {
        self.walker.visit(value);
    }

    /// Collect those `ty` names, a uniqued type walked once.
    pub fn ty(&mut self, ty: &Ty) {
        self.walker.ty(ty);
    }

    /// The bodies named.
    #[must_use]
    pub fn finish(self) -> BTreeSet<String> {
        self.walker.lifted
    }
}

impl Default for LiftedBodies<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// Erase in a static call's spelled receiver `S[…]` the arguments of the
/// struct's parameters among the callee's removed `ids`.
///
/// Each becomes `_REMOVED_ARG` as upstream's instance spells it, so the
/// receiver keeps one argument per binder. Returns whether it erased one. A receiver that
/// does not spell every parameter of its struct is left whole.
pub fn drop_receiver_arguments(
    receiver: &mut Option<Ty>,
    declarations: &Declarations,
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

/// Drop from one call of `target` the arguments of its removed parameters
/// `ids`.
///
/// Its compile-time parameters are `decls`. The arguments' entries in its
/// `instantiated_args` go too, when they align. Returns the indices in
/// `decls` of the parameters it dropped, when it dropped one. A removed
/// parameter's argument stays when the call omits a kept parameter whose
/// default reads it.
pub fn drop_arguments(
    target: &str,
    decls: &[ParamDecl],
    ids: &[ParamId],
    param_arg_regs: &mut [CallParamArg],
    instantiated_args: &mut Vec<TyArg>,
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
    if instantiated_args.len() == decls.len() {
        for &index in dropped.iter().rev() {
            instantiated_args.remove(index);
            changed = true;
        }
    }
    changed.then_some(dropped)
}

/// The serializer a census walks a value with, looking for the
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
    /// The struct reads a `layout` walk consults, beside what exporting a
    /// member's reads interns into.
    structs: Option<(&'n StructReads<'n, 'a>, &'n ExportContext)>,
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
    declarations: Option<&'n Declarations>,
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
    /// one, which every call omitting it evaluates at the call.
    fn signature(&mut self, declaration: &FunctionDeclaration) {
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

    /// Read [`StructReads::member_reads`] of `ty`, where the method's `Self`
    /// (its struct spelled with no arguments) runs the member over the
    /// struct at its own parameters.
    fn member_reads(&mut self, ty: TypeHandle, member: &'static str) -> result::Result<()> {
        if let Some((structs, params)) = self.structs {
            let reads = structs.member_reads(ty, member);
            self.visit(&export_ty_args(structs.context(), params, &reads)?);
        }
        Ok(())
    }

    /// [`Self::member_reads`] of the type `ty` imports as.
    fn member_reads_of(&mut self, ty: &Ty, member: &'static str) -> result::Result<()> {
        self.structs.map_or(Ok(()), |(structs, _)| {
            self.member_reads(import_type(structs.context(), ty)?, member)
        })
    }

    /// Read a call of `callee` as the copy or move it lowers when it is the
    /// copy or move constructor the member table of `constructed`, its
    /// result's type, records: the constructed value's arguments at the
    /// struct parameters the constructor kept ([`Self::member_call`]), or,
    /// with its removals not at hand, what the member reads and the call's
    /// own `parts` whole. Returns whether it is one.
    fn constructor_call<T: Serialize + ?Sized>(
        &mut self,
        declarations: &Declarations,
        callee: &str,
        constructed: Option<&Ty>,
        parts: &T,
        own_recorded: impl FnOnce(&[&ParamDecl]) -> bool,
    ) -> result::Result<bool> {
        if !is_lifecycle_constructor_call(declarations, callee, constructed) {
            return Ok(false);
        }
        if !self.member_call(declarations, callee, constructed, parts, own_recorded) {
            let member = if mojito_symbol::symbol::lifecycle_constructor(callee)
                .is_some_and(|(_, member)| member == "__moveinit__")
            {
                "__moveinit__"
            } else {
                "__copyinit__"
            };
            if let Some(ty) = constructed {
                self.member_reads_of(ty, member)?;
            }
            self.visit(parts);
        }
        Ok(true)
    }

    /// Read a call of `callee` as the drop it lowers when it is the
    /// destructor the member table of `dying`, its receiver's value type,
    /// records: the value's arguments at the struct parameters the
    /// destructor kept ([`Self::member_call`]), or, with its removals not
    /// at hand, what it reads and the call's own `parts` whole. Returns
    /// whether it is one.
    fn destructor_call<T: Serialize + ?Sized>(
        &mut self,
        declarations: &Declarations,
        callee: &str,
        dying: Option<&Ty>,
        parts: &T,
        own_recorded: impl FnOnce(&[&ParamDecl]) -> bool,
    ) -> result::Result<bool> {
        let Some(dying) =
            dying.filter(|dying| declarations.struct_member(dying, "__deinit__") == Some(callee))
        else {
            return Ok(false);
        };
        if !self.member_call(declarations, callee, Some(dying), parts, own_recorded) {
            self.member_reads_of(dying, "__deinit__")?;
            self.visit(parts);
        }
        Ok(true)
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
        declarations: &Declarations,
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
                .map_or(LayoutReads::All, |((structs, _), length)| {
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

/// The parameters a census may answer unread from `name`: its own
/// compile-time parameters and, for a method, its struct's, or for a nested
/// function, whose own parameters' owner is its source name, those and its
/// enclosing declarations' parameters, with the binders of the `comptime for`
/// regions each is declared in, each once. A lifted function binds
/// every binder it declares by its own arguments, whoever owns it, as
/// upstream's lifted function is an ordinary generator.
fn candidate_parameters<'d>(
    name: &'d str,
    declaration: &'d FunctionDeclaration,
    declarations: &'d Declarations,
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
