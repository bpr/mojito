//! Which compile-time parameters a function reads: the walk upstream's
//! `RemoveUnusedParams` takes over every attribute and type a generator's
//! ops hold.
//!
//! A binder is named by its identity wherever a value refers to one: a type
//! parameter, a dependent type, a parameter expression, a call's parameter
//! arguments. The walk is upstream's `AttrTypeWalker`: it visits each type,
//! parameter, and compile-time value nested in a part, and a reference to one
//! of the function's binders is a read of it. A signature nested in a part
//! that declares one again counts too, which keeps a parameter and never drops
//! one.
//!
//! [`ParameterReads`] is one function's census. Its caller hands it the values
//! of the body one by one, by their lowered layout or whole, and the calls and
//! lifecycle sites that read only what their members kept:
//! `remove-unused-params` off its ops. [`LiftedBodies`] collects
//! the bodies lifted from a function that its values name, and
//! [`drop_arguments`] and [`drop_receiver_arguments`] are what a call loses
//! for its callee's removed parameters.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashSet};

use pliron::context::Context;
use pliron::input_error_noloc;
use pliron::result::{Error, Result};
use pliron::r#type::TypeHandle;
use pliron::utils::table::HSet;

use crate::declaration::SlotParameter;
use crate::kgen::param::binder::ParamId;
use crate::kgen::param::error::ParamError;
use crate::kgen::param::type_value::open_type;
use mojito_ast::lang_items::LangItem;
use mojito_common::slot::VarId;
use mojito_symbol::symbol::{
    LiftedOwner, is_closure_storage_name, lifecycle_constructor, lifted_owner, owns_binder,
    removed_argument_generator, split_method_symbol,
};

use crate::attr_type_walker::HeldPart;
use crate::call_contract::CalleeResults;
use crate::kgen::declared_params::{DeclaredParam, DeclaredParams, is_removed};
use crate::kgen::module::{Callee, KgenModule};
use crate::kgen::param::callable::{FuncSymbolAttr, GeneratorAttr};
use crate::kgen::param::domain::declared_struct;
use crate::kgen::param::generator::{declared_type, retaining};
use crate::kgen::param::type_value::as_type;
use crate::kgen::param::{ParamKey, PayloadBinder};
use crate::kgen::parameter_evaluator::parameter_references;
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::kgen::pog::{
    CallableDefaultKey, CallableDefaultPayload, ConstraintKey, ConstraintOwner, DeclExtra,
    OptionalType, PogDefault,
};
use crate::kgen::types::{GeneratorType, ParamListType, ParamType, ParamTypeBody};
use crate::kgen::utils::space_expr;
use crate::lit::application::application;
use crate::lit::types::{RefPackType, RefType, StructType};
use crate::mojito::VariadicPackType;
use crate::mojito::call::{OptionalParam, PayloadParamArg};
use crate::mojito::param::HoleAttr;
use crate::mojito::slot::referent;
use crate::parameter_rules::{
    Removals, UnreadParameters, is_lifecycle_constructor_call, method_struct,
    supplied_parameter_arguments,
};
use crate::struct_reads::StructReads;
use crate::symbol_table::References;
use crate::types::{PayloadTyArg, dyn_cast, isa};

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
    census: Census<'d, 'a>,
    candidates: Vec<Candidate>,
}

impl<'d, 'a> ParameterReads<'d, 'a> {
    /// The census of `name`, the function `callee`, its signature read
    /// without the arguments `removed_args` it removed; `None` when
    /// it has no candidate parameters ([the module docs](self)). A nested
    /// or lifted body a value names reads what `nested` answers it kept,
    /// and a member call what `callees` answers its member kept, as
    /// `structs`, built with the same `callees`, answers a lifecycle member's
    /// reads.
    ///
    /// # Errors
    ///
    /// A declaration that does not read, or a type of no kind the walk lists.
    pub fn new(
        name: &str,
        (callee, removed_args): (&Callee, &[VarId]),
        structs: &'d StructReads<'d, 'a>,
        nested: &'d Removals<'a>,
        callees: &'d Removals<'a>,
    ) -> Result<Option<Self>> {
        if name == "__toplevel__" {
            return Ok(None);
        }
        let (ctx, module) = (structs.context(), structs.module());
        let candidates = candidate_parameters(ctx, module, name, (callee, removed_args))?;
        if candidates.is_empty() {
            return Ok(None);
        }
        let mut owners: Vec<String> = Vec::new();
        for owner in candidates.iter().map(|candidate| &*candidate.id.owner) {
            if !owners.iter().any(|seen| seen == owner) {
                owners.push(owner.to_string());
            }
        }
        let structure = method_struct(ctx, name, module)?;
        let mut bodies: Vec<String> = owners
            .iter()
            .filter(|owner| {
                structure
                    .as_ref()
                    .is_none_or(|(spelled, _)| spelled != *owner)
            })
            .cloned()
            .collect();
        // A function the check lifts from a body calls that body's nested
        // functions (`W.go$mk` from `$comptime$W.go$c0`), which read the
        // binders they keep.
        let lifted_from = match lifted_owner(name) {
            Some(LiftedOwner::Numbered(owner)) => Some(owner),
            _ => None,
        };
        for body in std::iter::once(name).chain(lifted_from) {
            if !bodies.iter().any(|seen| seen == body) {
                bodies.push(body.to_string());
            }
        }
        let storage = candidates
            .iter()
            .filter(|candidate| is_closure_storage_name(&candidate.id.owner))
            .map(|candidate| (candidate.name.clone(), candidate.id.clone()))
            .collect();
        let census = Census {
            owners,
            bodies,
            storage,
            structs,
            nested,
            callees,
            found: RefCell::default(),
            types: RefCell::default(),
            params: RefCell::default(),
        };
        let signature = SignatureParts::of(ctx, callee, removed_args);
        census
            .walk(Reading::Layout, |walk| signature.values(walk))
            .and_then(|()| census.walk(Reading::Whole, |walk| signature.parameters(walk)))
            .map_err(unwalked)?;
        Ok(Some(Self { census, candidates }))
    }

    /// Read `part` as the body's instructions are read: a struct type in
    /// it reads only the arguments its lowered layout reads.
    ///
    /// # Errors
    ///
    /// As [`Self::new`], as every read of the census.
    pub fn layout(&self, part: &HeldPart) -> Result<()> {
        self.census.part(Reading::Layout, part).map_err(unwalked)
    }

    /// Read `ty` as the body's register types are read, by its layout.
    ///
    /// # Errors
    ///
    /// As [`Self::layout`].
    pub fn layout_ty(&self, ty: TypeHandle) -> Result<()> {
        self.census.ty(Reading::Layout, ty).map_err(unwalked)
    }

    /// Read `part` whole, every binder it names.
    ///
    /// # Errors
    ///
    /// As [`Self::layout`].
    pub fn whole(&self, part: &HeldPart) -> Result<()> {
        self.census.part(Reading::Whole, part).map_err(unwalked)
    }

    /// Read `ty` whole, every binder it names.
    ///
    /// # Errors
    ///
    /// As [`Self::layout`].
    pub fn whole_ty(&self, ty: TypeHandle) -> Result<()> {
        self.census.ty(Reading::Whole, ty).map_err(unwalked)
    }

    /// Read the `parts` of a call whole.
    ///
    /// # Errors
    ///
    /// As [`Self::layout`].
    pub fn call_parts(&self, parts: CallParts<'_>) -> Result<()> {
        self.census.call_parts(parts).map_err(unwalked)
    }

    /// Read what the lifecycle `member` running on a value of `ty` reads
    /// of its arguments ([`StructReads::member_reads`]).
    ///
    /// # Errors
    ///
    /// As [`Self::layout`].
    pub fn member(&self, ty: TypeHandle, member: &'static str) -> Result<()> {
        self.census
            .arguments(&self.census.structs.member_reads(ty, member))
            .map_err(unwalked)
    }

    /// Read a call of the member `callee` on a value of type `receiver` as
    /// upstream's call, which passes the member's parameters as values,
    /// reads: the receiver's arguments at the struct parameters the member
    /// kept, and the call's own `parts`, each whole. Its operands and
    /// result read their layout with the body.
    ///
    /// Returns `false`, reading nothing, when the member's removals are not
    /// at hand, the receiver does not spell every parameter of the member's
    /// struct (a trait dispatch, a variadic struct), or the call does not
    /// record the own parameters the member kept.
    ///
    /// # Errors
    ///
    /// As [`Self::layout`].
    pub fn member_call(
        &self,
        callee: &str,
        receiver: Option<TypeHandle>,
        parts: CallParts<'_>,
    ) -> Result<bool> {
        let (ctx, module) = (self.context(), self.module());
        let Some(removed) = (self.census.callees)(callee) else {
            return Ok(false);
        };
        let Some(applied) = receiver
            .map(|receiver| referent(ctx, receiver).unwrap_or(receiver))
            .and_then(|receiver| declared_struct(ctx, receiver).map(|applied| applied.clone()))
        else {
            return Ok(false);
        };
        let Some(generator) = split_method_symbol(callee)
            .filter(|(owner, _)| *owner == applied.symbol)
            .and_then(|_| module.lookup_struct(&applied.symbol)?.generator(ctx))
            .filter(|generator| generator.decls.len() == applied.args.len())
        else {
            return Ok(false);
        };
        let own = module
            .function_type(ctx, callee)?
            .and_then(|signature| dyn_cast::<GeneratorType>(ctx, signature));
        let own = own.map_or(0, |own| {
            DeclaredParams::new(ctx, &own)
                .arguments_params()
                .filter(|param| owns_binder(callee, param.id().0) && !param.is_among(removed))
                .count()
        });
        if own > parts.instantiated_args.len() {
            return Ok(false);
        }
        let kept: Vec<PayloadTyArg> = DeclaredParams::new(ctx, &generator)
            .params()
            .iter()
            .zip(applied.args)
            .filter(|(param, _)| !param.is_among(removed))
            .map(|(_, argument)| argument)
            .collect();
        self.census.arguments(&kept).map_err(unwalked)?;
        self.call_parts(parts)?;
        let mut found = self.census.found.borrow_mut();
        found.member_callees.insert(callee.to_string());
        Ok(true)
    }

    /// Read a call of `callee`, its result of type `constructed`, as the
    /// copy or move it lowers when it is a copy or move constructor the
    /// struct's member table records: the constructed value's arguments at the
    /// struct parameters the constructor kept ([`Self::member_call`]), or,
    /// with its removals not at hand, what the member reads and the call's
    /// own `parts` whole. Returns whether it is one.
    ///
    /// # Errors
    ///
    /// As [`Self::layout`].
    pub fn constructor_call(
        &self,
        callee: &str,
        constructed: Option<TypeHandle>,
        parts: CallParts<'_>,
    ) -> Result<bool> {
        if !is_lifecycle_constructor_call(self.context(), self.module(), callee, constructed) {
            return Ok(false);
        }
        let moves =
            lifecycle_constructor(callee).is_some_and(|(_, member)| member == "__moveinit__");
        let member = if moves {
            "__moveinit__"
        } else {
            "__copyinit__"
        };
        self.lifecycle_call(callee, constructed, member, parts)?;
        Ok(true)
    }

    /// Read a call of `callee` on a receiver whose value type is `dying`
    /// as the drop it lowers when it is the destructor the struct's member
    /// table records: the value's arguments at the struct parameters the
    /// destructor kept ([`Self::member_call`]), or, with its removals not
    /// at hand, what it reads and the call's own `parts` whole. Returns
    /// whether it is one.
    ///
    /// # Errors
    ///
    /// As [`Self::layout`].
    pub fn destructor_call(
        &self,
        callee: &str,
        dying: Option<TypeHandle>,
        parts: CallParts<'_>,
    ) -> Result<bool> {
        let (ctx, module) = (self.context(), self.module());
        let destroys = dying
            .and_then(|ty| module.lookup_struct(&declared_struct(ctx, ty)?.symbol))
            .and_then(|structure| structure.member(ctx, "__deinit__"))
            .is_some_and(|member| member == callee);
        if destroys {
            self.lifecycle_call(callee, dying, "__deinit__", parts)?;
        }
        Ok(destroys)
    }

    /// Read the `__deinit__` of each of `structs`, those the values the body
    /// tears down reach ([`destroyed_by`](crate::lifecycle_rules::destroyed_by)).
    ///
    /// # Errors
    ///
    /// As [`Self::layout`].
    pub fn destroyed(&self, structs: &[TypeHandle]) -> Result<()> {
        structs
            .iter()
            .try_for_each(|ty| self.member(*ty, "__deinit__"))
    }

    /// The candidates whose read takes a slot
    /// (`AstType::binder_read_takes_slot` in the check), by the name a
    /// lowered body's allocation for it carries.
    pub fn slot_binders(&self) -> HashSet<String> {
        self.candidates
            .iter()
            .filter(|candidate| candidate.takes_slot)
            .map(|candidate| candidate.name.clone())
            .collect()
    }

    /// The census's answer, the candidates named in `slot_reads` read too
    /// ([`Self::slot_binders`]).
    pub fn finish(self, slot_reads: &HashSet<String>) -> UnreadParameters {
        let Self { census, candidates } = self;
        let consulted = census.structs.consulted();
        let Found {
            slots,
            nested_removals,
            reads_all,
            mut member_callees,
        } = census.found.into_inner();
        if reads_all {
            return UnreadParameters::default();
        }
        let read = |candidate: &Candidate| {
            let id = &candidate.id;
            census
                .owners
                .iter()
                .position(|owner| **owner == *id.owner)
                .is_some_and(|owner| slots.contains(&(owner, id.slot as u64)))
                || slot_reads.contains(&candidate.name)
                || nested_removals.iter().any(|removed| !removed.contains(id))
        };
        // A value pack's arguments bind its list binder, so the pack's
        // visible binder and its list binder are kept or removed together.
        let partner = |candidate: &Candidate| {
            candidates.iter().find(|other| {
                candidate.list.as_ref() == Some(&other.id)
                    || other.list.as_ref() == Some(&candidate.id)
            })
        };
        let mut unread: Vec<ParamId> = candidates
            .iter()
            .filter(|candidate| {
                !read(candidate) && partner(candidate).is_none_or(|partner| !read(partner))
            })
            .map(|candidate| candidate.id.clone())
            .collect();
        unread.sort();
        member_callees.extend(consulted);
        UnreadParameters {
            params: unread,
            member_callees,
        }
    }

    /// Read the call `parts` of `callee`, which the lifecycle `member` of a
    /// value of type `ty` lowers to.
    fn lifecycle_call(
        &self,
        callee: &str,
        ty: Option<TypeHandle>,
        member: &'static str,
        parts: CallParts<'_>,
    ) -> Result<()> {
        if self.member_call(callee, ty, parts)? {
            return Ok(());
        }
        ty.map_or(Ok(()), |ty| self.member(ty, member))?;
        self.call_parts(parts)
    }

    const fn context(&self) -> &'d Context {
        self.census.structs.context()
    }

    const fn module(&self) -> &'d KgenModule {
        self.census.structs.module()
    }
}

/// What a call holds beside its operands: the type of the error it may raise,
/// and its compile-time arguments.
#[derive(Clone, Copy)]
pub struct CallParts<'c> {
    pub raises: Option<TypeHandle>,
    pub param_args: &'c [PayloadParamArg],
    pub instantiated_args: &'c [PayloadTyArg],
}

/// The bodies lifted from a function that its values name
/// (`$comptime$f$…`, `$default$f$…`), of which [`ParameterReads`] reads the
/// binders each kept.
pub struct LiftedBodies<'c> {
    ctx: &'c Context,
    names: RefCell<BTreeSet<String>>,
    types: RefCell<HSet<TypeHandle>>,
}

impl<'c> LiftedBodies<'c> {
    /// None named yet.
    #[must_use]
    pub fn new(ctx: &'c Context) -> Self {
        Self {
            ctx,
            names: RefCell::default(),
            types: RefCell::default(),
        }
    }

    /// Collect those the signature of `callee` names.
    ///
    /// # Errors
    ///
    /// A type of no kind the walk lists.
    pub fn signature(&self, callee: &Callee) -> Result<()> {
        let signature = SignatureParts::of(self.ctx, callee, &[]);
        self.walk(|walk| {
            signature.values(walk)?;
            signature.parameters(walk)
        })
    }

    /// Collect those `part` names.
    ///
    /// # Errors
    ///
    /// As [`Self::signature`].
    pub fn part(&self, part: &HeldPart) -> Result<()> {
        if let HeldPart::Symbol(symbol) = part {
            self.refer(symbol);
        }
        self.walk(|walk| part.walk(walk))
    }

    /// Collect those `ty` names, a type walked once.
    ///
    /// # Errors
    ///
    /// As [`Self::signature`].
    pub fn ty(&self, ty: TypeHandle) -> Result<()> {
        if !self.types.borrow_mut().insert(ty) {
            return Ok(());
        }
        self.walk(|walk| walk.ty(ty).map(|_| ()))
    }

    /// The bodies named.
    #[must_use]
    pub fn finish(self) -> BTreeSet<String> {
        self.names.into_inner()
    }

    fn walk(
        &self,
        visit: impl FnOnce(
            &mut Replacing<'_, References<&dyn Fn(&str)>>,
        ) -> std::result::Result<(), ParamError>,
    ) -> Result<()> {
        let refer = |symbol: &str| self.refer(symbol);
        let references = References(&refer as &dyn Fn(&str));
        visit(&mut Replacing::new(self.ctx, &references)).map_err(unwalked)
    }

    fn refer(&self, symbol: &str) {
        if lifted_from(symbol).is_some() {
            self.names.borrow_mut().insert(symbol.to_string());
        }
    }
}

/// Erase in a static call's spelled receiver `S[…]` the arguments of the
/// struct's parameters among the callee's removed `ids`.
///
/// Each becomes `_REMOVED_ARG` as upstream's instance spells it, so the
/// receiver keeps one argument per binder. The receiver without them, or
/// `None` when it erases none. A receiver that
/// does not spell every parameter of its struct is left whole.
pub fn drop_receiver_arguments(
    ctx: &Context,
    module: &KgenModule,
    receiver: TypeHandle,
    ids: &[ParamId],
) -> Option<TypeHandle> {
    let applied = declared_struct(ctx, receiver)?.clone();
    let generator = module
        .lookup_struct(&applied.symbol)?
        .generator(ctx)
        .filter(|generator| applied.args.len() >= generator.decls.len())?;
    let declared = DeclaredParams::new(ctx, &generator);
    let mut arguments = applied.args;
    let mut erased = false;
    for (param, argument) in declared.params().iter().zip(&mut arguments) {
        if !param.is_origin() && param.is_among(ids) && !is_removed(ctx, argument) {
            *argument = param.removed_argument(ctx);
            erased = true;
        }
    }
    erased.then(|| application(ctx, &applied.symbol, arguments))
}

/// Drop from one call the arguments of its callee's removed parameters
/// `ids`.
///
/// Its compile-time parameters are `decls`'. The arguments' entries in its
/// `instantiated_args` go too, when they align. Returns the positions in
/// `decls` of the parameters it dropped, when it dropped one. A removed
/// parameter's argument stays when the call omits a kept parameter whose
/// default reads it.
///
/// # Errors
///
/// A default holding a type of no kind the walk lists.
pub fn drop_arguments(
    ctx: &Context,
    decls: &GeneratorType,
    ids: &[ParamId],
    param_args: &mut [PayloadParamArg],
    instantiated_args: &mut Vec<PayloadTyArg>,
) -> Result<Option<Vec<usize>>> {
    let supplied = supplied_parameter_arguments(decls, param_args);
    let declared = DeclaredParams::new(ctx, decls);
    let params = declared.params();
    let mut defaulted = Vec::new();
    for (index, param) in params.iter().enumerate() {
        if !param.is_among(ids) && !supplied.iter().any(|(named, _)| *named == index) {
            default_references(ctx, &param.pog.default, &mut defaulted).map_err(unwalked)?;
        }
    }
    let dropped: Vec<usize> = params
        .iter()
        .enumerate()
        .filter(|(_, param)| {
            param.is_among(ids) && !defaulted.iter().any(|binder| param.is(binder))
        })
        .map(|(index, _)| index)
        .collect();
    let mut changed = false;
    for (_, position) in supplied
        .into_iter()
        .filter(|(index, _)| dropped.contains(index))
    {
        let argument = &mut param_args[position];
        changed |= argument.value || argument.expr != OptionalParam::Absent;
        argument.value = false;
        argument.expr = OptionalParam::Absent;
    }
    // The solved arguments hold a value for every parameter of `decls`.
    if instantiated_args.len() == params.len() {
        for &index in dropped.iter().rev() {
            instantiated_args.remove(index);
            changed = true;
        }
    }
    Ok(changed.then_some(dropped))
}

/// `decls` without its parameters at the ascending positions `dropped`
/// ([`drop_arguments`]).
pub fn without_parameters(ctx: &Context, decls: &GeneratorType, dropped: &[usize]) -> TypeHandle {
    let kept: Vec<usize> = (0..decls.decls.len())
        .filter(|index| !dropped.contains(index))
        .collect();
    declared_type(ctx, retaining(decls, &kept))
}

/// A compile-time parameter a census may answer unread.
struct Candidate {
    id: ParamId,
    /// Its name, a pack's without its `*`.
    name: String,
    /// The implicit list binder a pack's visible parameter is declared over.
    list: Option<ParamId>,
    /// Whether a read of it takes a slot
    /// (`AstType::binder_read_takes_slot` in the check).
    takes_slot: bool,
}

impl Candidate {
    fn new(ctx: &Context, param: &DeclaredParam<'_>) -> Self {
        Self {
            id: param.param_id(),
            name: param.pog.name.trim_start_matches('*').to_string(),
            list: param
                .pack_list(ctx)
                .map(|list| ParamId::new(&list.owner, list.slot as usize)),
            takes_slot: matches!(param.decl, DeclExtra::Value { .. })
                && (isa::<VariadicPackType>(ctx, param.input)
                    || isa::<ParamListType>(ctx, param.input)),
        }
    }
}

/// How a walk reads the arguments of a struct type it reaches, and whether a
/// binder it reaches is read.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Reading {
    /// As upstream's walk over `LowerLIT`'s structural types does: a struct
    /// type reads only the arguments its lowered layout reads. A value
    /// argument, a dependent type, and a projection it reads name their
    /// binders whole.
    Layout,
    /// Every binder named.
    Whole,
    /// None: an argument no layout reads, or one an application passes for a
    /// binder its lifted body removed. The bodies it names are still read.
    Erased,
}

impl Reading {
    /// How a part that names its binders whole is read within this one.
    const fn whole(self) -> Self {
        match self {
            Self::Layout | Self::Whole => Self::Whole,
            Self::Erased => Self::Erased,
        }
    }
}

/// What a census has read so far.
#[derive(Default)]
struct Found<'a> {
    /// The binders a walked value names, as the index of their owner in
    /// [`Census::owners`] and their slot.
    slots: BTreeSet<(usize, u64)>,
    /// The removals of each body nested in an owner that a walked value
    /// names: it reads every candidate they do not hold.
    nested_removals: Vec<&'a [ParamId]>,
    /// Whether a walked value names a body lifted from an owner or nested
    /// in one with no removals at hand, or holds an unbound hole, so that
    /// every parameter counts as read.
    reads_all: bool,
    /// The member callees whose removals a call read.
    member_callees: BTreeSet<String>,
}

/// The walk of one census, looking for the binders of `owners`.
struct Census<'d, 'a> {
    owners: Vec<String>,
    /// The functions whose nested (`f$…`) and lifted (`$comptime$f$…`)
    /// bodies a walked value may name.
    bodies: Vec<String>,
    /// The candidates a closure's storage declares, by name, each standing for
    /// the enclosing binder of that name.
    storage: Vec<(String, ParamId)>,
    /// What a struct's layout and its members read, and the module both
    /// structs and bodies are declared in.
    structs: &'d StructReads<'d, 'a>,
    /// The removals of the nested bodies a walked value names.
    nested: &'d Removals<'a>,
    /// The removals of the members a call names.
    callees: &'d Removals<'a>,
    found: RefCell<Found<'a>>,
    /// Each type and parameter walked so far, which many registers and slots
    /// share.
    types: RefCell<HSet<(TypeHandle, Reading)>>,
    params: RefCell<HSet<(ParamKey, Reading)>>,
}

impl<'d, 'a> Census<'d, 'a> {
    /// Run `visit` over a walk reading as `reading` says.
    fn walk<T>(
        &self,
        reading: Reading,
        visit: impl FnOnce(&mut Replacing<'_, Reader<'_, 'd, 'a>>) -> std::result::Result<T, ParamError>,
    ) -> std::result::Result<T, ParamError> {
        let reader = Reader {
            census: self,
            reading,
        };
        visit(&mut Replacing::new(self.structs.context(), &reader))
    }

    fn ty(&self, reading: Reading, ty: TypeHandle) -> std::result::Result<(), ParamError> {
        self.walk(reading, |walk| walk.ty(ty).map(|_| ()))
    }

    fn part(&self, reading: Reading, part: &HeldPart) -> std::result::Result<(), ParamError> {
        match part {
            HeldPart::Symbol(symbol) => self.refer(symbol),
            HeldPart::TypeArgs(arguments) => arguments
                .iter()
                .try_for_each(|argument| self.argument(reading, argument)),
            HeldPart::Constant(constant)
                if let Some(key) = constant.closed(self.structs.context()) =>
            {
                self.walk(reading, |walk| walk.replacer().constant(walk, key))?;
                match constant.receiver() {
                    Some(receiver) => self.ty(reading, receiver),
                    None => Ok(()),
                }
            }
            _ => self.walk(reading, |walk| part.walk(walk)),
        }
    }

    /// Read `argument`, of an application read as `reading` says: a value
    /// names its binders whole.
    fn argument(
        &self,
        reading: Reading,
        argument: &PayloadTyArg,
    ) -> std::result::Result<(), ParamError> {
        let reading = match argument {
            PayloadTyArg::Val(_) => reading.whole(),
            PayloadTyArg::Ty(_) | PayloadTyArg::Origin(_) => reading,
        };
        self.walk(reading, |walk| walk.ty_arg(argument).map(|_| ()))
    }

    /// Read `arguments` whole.
    fn arguments(&self, arguments: &[PayloadTyArg]) -> std::result::Result<(), ParamError> {
        arguments
            .iter()
            .try_for_each(|argument| self.argument(Reading::Whole, argument))
    }

    /// Read the `parts` of a call whole.
    fn call_parts(&self, parts: CallParts<'_>) -> std::result::Result<(), ParamError> {
        if let Some(raises) = parts.raises {
            self.ty(Reading::Whole, raises)?;
        }
        self.arguments(parts.instantiated_args)?;
        parts
            .param_args
            .iter()
            .try_for_each(|argument| match argument.expr {
                OptionalParam::Some(expr) => {
                    self.walk(Reading::Whole, |walk| walk.param(expr).map(|_| ()))
                }
                OptionalParam::Absent => Ok(()),
            })
    }

    /// Note a read of `binder`.
    fn note(&self, owner: &str, slot: u64) {
        if let Some(owner) = self.owners.iter().position(|held| held == owner) {
            self.found.borrow_mut().slots.insert((owner, slot));
        }
    }

    /// Read what the body `symbol` names reads of the census's candidates,
    /// when it is one of an owner's, or nested beside the function.
    fn refer(&self, symbol: &str) -> std::result::Result<(), ParamError> {
        // A body's clone without its unused arguments is the body, not
        // one nested in it.
        if let Some(lifted) = lifted_from(symbol) {
            return if self.is_owned(lifted) {
                self.lifted_reads(symbol)
            } else {
                Ok(())
            };
        }
        if !self.is_owned(symbol) {
            return self.sibling_reads(symbol);
        }
        let mut found = self.found.borrow_mut();
        match (self.nested)(symbol) {
            Some(removed) => found.nested_removals.push(removed),
            None => found.reads_all = true,
        }
        Ok(())
    }

    /// Whether the body `name`, a lifted one's without its prefix, is one of
    /// an owner's.
    fn is_owned(&self, name: &str) -> bool {
        let name = removed_argument_generator(name);
        self.bodies.iter().any(|owner| {
            name.strip_prefix(owner.as_str())
                .is_some_and(|rest| rest.starts_with('$'))
        })
    }

    /// The binders of an owner the body `name`, nested in a declaration
    /// that encloses the function rather than in the function itself,
    /// keeps: those of its binder scope ([`candidate_parameters`]) that its
    /// removals do not hold, or all of them when they are not at hand. A
    /// sibling declared in the same `comptime for` is a generator over the
    /// loop's binder as the function is, so a call of it reads the binder
    /// when the sibling kept it, as upstream's lifted closure reads the
    /// generator it calls with that generator's unused parameters removed. A
    /// closure's method reads its storage's parameter of the binder's name,
    /// which the elaborator binds the sibling's from.
    fn sibling_reads(&self, name: &str) -> std::result::Result<(), ParamError> {
        let (ctx, module) = (self.structs.context(), self.structs.module());
        let Some(callee) = module
            .callee(ctx, name)
            .map_err(|error| undeclared(&error))?
            .filter(|callee| callee.enclosing.is_some())
        else {
            return Ok(());
        };
        let removed = (self.nested)(name).unwrap_or_default();
        let candidates = candidate_parameters(ctx, module, name, (callee, &[]))
            .map_err(|error| undeclared(&error))?;
        for candidate in candidates {
            if !removed.contains(&candidate.id) {
                self.note(&candidate.id.owner, candidate.id.slot as u64);
                let held = |(name, _): &&(String, ParamId)| *name == candidate.name;
                for (_, held) in self.storage.iter().filter(held) {
                    self.note(&held.owner, held.slot as u64);
                }
            }
        }
        Ok(())
    }

    /// The binders of an owner the lifted body `name` declares and its
    /// removals keep: every one it declares when they are not at hand, as
    /// a lifted body reads no binder it does not declare, and every
    /// parameter when its declaration is not either.
    fn lifted_reads(&self, name: &str) -> std::result::Result<(), ParamError> {
        let Some(generator) = self.lifted_generator(name)? else {
            self.found.borrow_mut().reads_all = true;
            return Ok(());
        };
        let removed = (self.nested)(name).unwrap_or_default();
        for param in DeclaredParams::new(self.structs.context(), &generator).arguments_params() {
            if !param.is_among(removed) {
                let (owner, slot) = param.id();
                self.note(owner, slot);
            }
        }
        Ok(())
    }

    /// Which of the binders the lifted body `name` declares its removals keep,
    /// by position, when `name` is an owner's and they are at hand: an
    /// application of it passes `args`, its binders' arguments, in declaration
    /// order ([`DeclaredParams::applied_view`]), and one for a removed binder is
    /// no read, as upstream's `RemoveUnusedParams` rewrote the application
    /// without it.
    fn lifted_kept_positions(
        &self,
        name: &str,
        args: &[ParamKey],
    ) -> std::result::Result<Option<Vec<bool>>, ParamError> {
        let Some(removed) = lifted_from(name)
            .filter(|lifted| self.is_owned(lifted))
            .and_then(|_| (self.nested)(name))
        else {
            return Ok(None);
        };
        let ctx = self.structs.context();
        Ok(self.lifted_generator(name)?.map(|generator| {
            (DeclaredParams::new(ctx, &generator).applied_view(ctx, args))
                .params()
                .iter()
                .map(|param| !param.is_among(removed))
                .collect()
        }))
    }

    /// The `!kgen.generator` of the declared function `name`.
    fn lifted_generator(
        &self,
        name: &str,
    ) -> std::result::Result<Option<GeneratorType>, ParamError> {
        let ctx = self.structs.context();
        let signature = self
            .structs
            .module()
            .function_type(ctx, name)
            .map_err(|error| undeclared(&error))?;
        Ok(signature.and_then(|signature| {
            dyn_cast::<GeneratorType>(ctx, signature).map(|generator| generator.clone())
        }))
    }
}

/// The visitor of one [`Census`] walk. It replaces nothing, and each part it
/// walks itself is answered for as it is.
struct Reader<'w, 'd, 'a> {
    census: &'w Census<'d, 'a>,
    reading: Reading,
}

impl Reader<'_, '_, '_> {
    /// Note a read of `binder`, unless nothing here is read.
    fn note(&self, owner: &str, slot: u64) {
        if self.reading != Reading::Erased {
            self.census.note(owner, slot);
        }
    }

    /// Read the bodies the type of the constant `key` names, and no binder.
    fn type_of(&self, key: ParamKey) -> std::result::Result<(), ParamError> {
        (self.census).ty(Reading::Erased, key.ty(self.census.structs.context()))
    }

    /// Read the constant `key`. The type of a struct, a function, or memory is no
    /// more read than the type of the value the op holds it for.
    fn constant(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> std::result::Result<(), ParamError> {
        let ctx = walk.context();
        if let Some(held) = key.dyn_cast::<FuncSymbolAttr>(ctx) {
            self.census.refer(&held.symbol)?;
            self.arguments(&held.arguments, |_| self.reading)?;
            return self.type_of(key);
        }
        if let Some(symbol) = key.as_struct(ctx).and_then(|held| held.symbol(ctx)) {
            self.census.refer(&symbol)?;
        }
        if as_type(ctx, key).is_some() || key.isa::<GeneratorAttr>(ctx) {
            return (key.expression(ctx).replace_sub_elements(ctx, key, walk)).map(|_| ());
        }
        self.type_of(key)?;
        (key.below(ctx).into_iter()).try_for_each(|part| self.constant(walk, part))
    }

    /// Read `arguments`, each as `reading` says of its position.
    fn arguments(
        &self,
        arguments: &[PayloadTyArg],
        reading: impl Fn(usize) -> Reading,
    ) -> std::result::Result<(), ParamError> {
        arguments
            .iter()
            .enumerate()
            .try_for_each(|(position, argument)| self.census.argument(reading(position), argument))
    }

    /// Read what the callable default `default` names that the walk of its
    /// parts leaves: a function, whose arguments name their binders whole, and
    /// another parameter.
    fn callable_default(
        &self,
        ctx: &Context,
        default: CallableDefaultKey,
    ) -> std::result::Result<(), ParamError> {
        match default.get(ctx) {
            CallableDefaultPayload::Symbol { symbol, arguments } => {
                self.census.refer(symbol)?;
                self.arguments(arguments, |_| self.reading)
            }
            CallableDefaultPayload::Parameter(binder) => {
                self.note(&binder.owner, binder.slot);
                Ok(())
            }
            CallableDefaultPayload::If {
                then_value,
                else_value,
                ..
            } => {
                self.callable_default(ctx, *then_value)?;
                self.callable_default(ctx, *else_value)
            }
        }
    }
}

impl ParameterReplacer for Reader<'_, '_, '_> {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let first = self.census.types.borrow_mut().insert((ty, self.reading));
        if !first {
            return Ok(Some(ty));
        }
        if let Some(applied) = dyn_cast::<StructType>(ctx, ty) {
            self.census.refer(&applied.symbol)?;
            let reads = (self.reading == Reading::Layout).then(|| {
                let structs = self.census.structs;
                structs.argument_reads(&applied.symbol, applied.args.len())
            });
            self.arguments(&applied.args, |position| match &reads {
                Some(reads) if !reads.reads(position) => Reading::Erased,
                _ => self.reading,
            })?;
            return Ok(Some(ty));
        }
        // A reference's mutability is no read of the `mut=` binder it names,
        // as its origin is none, since both erase from the layout.
        if let Some(reference) = dyn_cast::<RefType>(ctx, ty) {
            walk.ty(reference.referent)?;
            walk.param(reference.origin.uncast(ctx))?;
            if let Some(space) = space_expr(&reference.address_space) {
                walk.param(space)?;
            }
            return Ok(Some(ty));
        }
        if let Some(pack) = dyn_cast::<RefPackType>(ctx, ty) {
            for element in &pack.elements {
                walk.ty(*element)?;
            }
            walk.param(pack.origin.uncast(ctx))?;
            return Ok(Some(ty));
        }
        if let Some(parameter) = dyn_cast::<ParamType>(ctx, ty) {
            match &parameter.0 {
                ParamTypeBody::Binder { binder, .. } => self.note(&binder.owner, binder.slot),
                ParamTypeBody::SelfType => {}
                ParamTypeBody::Assoc { .. } | ParamTypeBody::Expr(_)
                    if self.reading == Reading::Layout =>
                {
                    self.census.ty(Reading::Whole, ty)?;
                    return Ok(Some(ty));
                }
                ParamTypeBody::Assoc { base, args, .. } => {
                    walk.ty(*base)?;
                    self.arguments(args, |_| self.reading)?;
                    return Ok(Some(ty));
                }
                ParamTypeBody::Expr(key) => {
                    walk.param(*key)?;
                    return Ok(Some(ty));
                }
            }
        }
        if let Some(generator) = dyn_cast::<GeneratorType>(ctx, ty) {
            for (decl, pog) in generator.decls.iter().zip(&generator.params.pogs) {
                let (owner, slot) = decl.id();
                self.note(owner, slot);
                if let PogDefault::Callable(default) = pog.default {
                    self.callable_default(ctx, default)?;
                }
            }
        }
        Ok(None)
    }

    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        // An origin is no read, and a root's type holds a mutability alone, no
        // read as a reference's is none.
        if key.is_origin(ctx) {
            return Ok(key.is_origin_root(ctx).then_some(key));
        }
        let first = self.census.params.borrow_mut().insert((key, self.reading));
        if !first {
            return Ok(Some(key));
        }
        walk.ty(key.ty(ctx))?;
        if let Some(binder) = key.decl_ref(ctx) {
            self.note(&binder.owner, binder.slot);
        } else if key.isa::<HoleAttr>(ctx) {
            self.census.found.borrow_mut().reads_all = true;
        } else if key.is_constant(ctx) {
            self.constant(walk, key)?;
            return Ok(Some(key));
        } else if let Some(ty) = open_type(ctx, key) {
            walk.ty(ty)?;
        } else if let Some((function, args)) = key.application(ctx) {
            self.census.refer(function)?;
            let kept = self.census.lifted_kept_positions(function, args)?;
            for (position, arg) in args.iter().enumerate() {
                let read = kept
                    .as_ref()
                    .is_none_or(|kept| kept.get(position).copied().unwrap_or_default());
                if read {
                    walk.param(*arg)?;
                } else {
                    self.census.walk(Reading::Erased, |walk| walk.param(*arg))?;
                }
            }
            return Ok(Some(key));
        }
        for operand in key.operands(ctx) {
            walk.param(operand)?;
        }
        Ok(Some(key))
    }

    fn try_replace_binder(
        &self,
        _: &mut Replacing<'_, Self>,
        binder: &PayloadBinder,
    ) -> Replaced<ParamKey> {
        self.note(&binder.owner, binder.slot);
        Ok(None)
    }
}

/// What a function's signature holds that its body does not: its runtime
/// parameters, collectors, result, and error, and its `where` clauses and
/// each compile-time parameter's type and constraints. Not a compile-time
/// parameter's default, nor a runtime one, which every call omitting it
/// evaluates at the call. Nor its receiver, which its parameters' owner types.
struct SignatureParts {
    values: Vec<TypeHandle>,
    params: Vec<TypeHandle>,
    constraints: Vec<ConstraintKey>,
}

impl SignatureParts {
    /// Those of `callee`, without its parameter slots `removed`.
    fn of(ctx: &Context, callee: &Callee, removed: &[VarId]) -> Self {
        let operands = &callee.operands;
        let mut values: Vec<TypeHandle> = (0..operands.slot_count())
            .filter(|slot| !removed.contains(&(*slot as VarId)))
            .filter_map(|slot| operands.slot(slot))
            .filter(|(parameter, _)| *parameter != SlotParameter::Receiver)
            .map(|(_, input)| input.ty)
            .collect();
        if let Some(results) = CalleeResults::of(ctx, callee.signature) {
            values.push(results.returned);
            values.extend(results.error);
        }
        let mut parts = Self {
            values,
            params: Vec::new(),
            constraints: Vec::new(),
        };
        let Some(generator) = dyn_cast::<GeneratorType>(ctx, callee.signature) else {
            return parts;
        };
        let declared = DeclaredParams::new(ctx, &generator);
        for param in declared.arguments_params() {
            parts.params.extend(match param.decl {
                DeclExtra::Type { callable_bound, .. } => match callable_bound {
                    OptionalType::Some(bound) => Some(*bound),
                    OptionalType::Absent => None,
                },
                // A value pack's `ParameterList` names its own list
                // binder, which that is no read of: the two are kept or
                // removed together.
                DeclExtra::Value { .. } if param.pack_list(ctx).is_some() => {
                    pack_element(ctx, param.input)
                }
                DeclExtra::Value { .. } => Some(param.input),
                DeclExtra::Origin { .. } => None,
            });
        }
        parts.constraints.extend(
            generator
                .params
                .body_constraints
                .iter()
                .filter(|held| match held.decl {
                    ConstraintOwner::Function => true,
                    ConstraintOwner::Decl(at) => declared
                        .params()
                        .get(at as usize)
                        .is_some_and(DeclaredParam::is_argument),
                })
                .map(|held| held.constraint),
        );
        parts
    }

    /// Walk the runtime parameters, collectors, result, and error.
    fn values<R: ParameterReplacer + ?Sized>(
        &self,
        walk: &mut Replacing<'_, R>,
    ) -> std::result::Result<(), ParamError> {
        self.values
            .iter()
            .try_for_each(|ty| walk.ty(*ty).map(|_| ()))
    }

    /// Walk the `where` clauses and the compile-time parameters' types.
    fn parameters<R: ParameterReplacer + ?Sized>(
        &self,
        walk: &mut Replacing<'_, R>,
    ) -> std::result::Result<(), ParamError> {
        self.params
            .iter()
            .try_for_each(|ty| walk.ty(*ty).map(|_| ()))?;
        self.constraints
            .iter()
            .try_for_each(|constraint| walk.constraint(*constraint).map(|_| ()))
    }
}

/// The type of each value the pack whose visible parameter is of type `ty`
/// binds; `None` for a pack of types.
fn pack_element(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    let list = dyn_cast::<StructType>(ctx, ty)
        .filter(|list| list.symbol == LangItem::ParameterList.linked())?;
    match list.args.first() {
        Some(PayloadTyArg::Ty(element)) => Some(*element),
        _ => Some(ty),
    }
}

/// The parameters a census may answer unread from `name`, the function
/// `callee`: its own
/// compile-time parameters and, for a method, its struct's, or for a nested
/// function, whose own parameters' owner is its source name, those and its
/// enclosing declarations' parameters, with the binders of the `comptime for`
/// regions each is declared in, each once. A lifted function binds
/// every binder it declares by its own arguments, whoever owns it, as
/// upstream's lifted function is an ordinary generator. A closure method that
/// removed its receiver, one of its arguments `removed_args`, is no method.
fn candidate_parameters(
    ctx: &Context,
    module: &KgenModule,
    name: &str,
    (callee, removed_args): (&Callee, &[VarId]),
) -> Result<Vec<Candidate>> {
    let of = |handle: TypeHandle, keeps: &dyn Fn(&DeclaredParam<'_>) -> bool| {
        dyn_cast::<GeneratorType>(ctx, handle).map_or_default(|generator| {
            let declared = DeclaredParams::new(ctx, &generator);
            let params = declared.params().iter();
            let kept = params.filter(|param| keeps(param));
            kept.map(|param| Candidate::new(ctx, param)).collect()
        })
    };
    let argument = |param: &DeclaredParam<'_>| param.is_argument();
    let binder = |param: &DeclaredParam<'_>| !param.is_origin();
    if lifted_owner(name).is_some() {
        return Ok(of(callee.signature, &argument));
    }
    let closure_method = callee.is_closure_method() && !removed_args.contains(&0);
    // A nested body's own parameters, and a closure method's, keep the
    // owner their source declaration gave them.
    let mut candidates: Vec<Candidate> = if callee.enclosing.is_some() || closure_method {
        let mut own = of(callee.signature, &binder);
        own.extend(of(callee.region_binders, &|_| true));
        own
    } else {
        of(callee.signature, &|param| {
            binder(param) && owns_binder(name, param.id().0)
        })
    };
    let mut enclosing = Vec::new();
    // A method's struct parameters, and those of the struct whose method a
    // nested body is declared in: upstream's method generator lists them
    // before its own, and the lifted closure's generator inherits them.
    if let Some((_, params)) = method_struct(ctx, name, module)? {
        let declared = DeclaredParams::new(ctx, &params);
        let params = declared.params().iter();
        enclosing.extend(params.map(|param| Candidate::new(ctx, param)));
    }
    let mut link = callee.enclosing.as_deref();
    while let Some(outer) = link
        .map(|outer| module.callee(ctx, outer))
        .transpose()?
        .flatten()
    {
        enclosing.extend(of(outer.signature, &binder));
        enclosing.extend(of(outer.region_binders, &|_| true));
        link = outer.enclosing.as_deref();
    }
    for candidate in enclosing {
        if !candidates.iter().any(|seen| seen.id == candidate.id) {
            candidates.push(candidate);
        }
    }
    Ok(candidates)
}

/// Add to `references` each binder the parameter default `default` names.
fn default_references(
    ctx: &Context,
    default: &PogDefault,
    references: &mut Vec<PayloadBinder>,
) -> std::result::Result<(), ParamError> {
    match default {
        PogDefault::Value(key) => {
            references.extend(parameter_references(ctx, &PayloadTyArg::Val(*key))?);
        }
        PogDefault::Type(ty) => {
            references.extend(parameter_references(ctx, &PayloadTyArg::Ty(*ty))?);
        }
        PogDefault::Callable(default) => match default.get(ctx) {
            CallableDefaultPayload::Symbol { arguments, .. } => {
                for argument in arguments {
                    references.extend(parameter_references(ctx, argument)?);
                }
            }
            CallableDefaultPayload::Parameter(binder) => references.push(binder.clone()),
            CallableDefaultPayload::If {
                condition,
                then_value,
                else_value,
            } => {
                references.extend(parameter_references(ctx, &PayloadTyArg::Val(*condition))?);
                for value in [then_value, else_value] {
                    default_references(ctx, &PogDefault::Callable(*value), references)?;
                }
            }
        },
        // A function argument's, never a parameter's.
        PogDefault::Absent
        | PogDefault::Elided
        | PogDefault::Argument(_)
        | PogDefault::Declared { .. } => {}
    }
    Ok(())
}

/// The name a lifted body's `symbol` spells after its prefix, which its
/// owner's leads; `None` for any other symbol.
fn lifted_from(symbol: &str) -> Option<&str> {
    symbol
        .strip_prefix("$comptime$")
        .or_else(|| symbol.strip_prefix("$default$"))
}

/// The refusal of a walk that reached a part it does not list.
fn unwalked(error: ParamError) -> Error {
    input_error_noloc!(error)
}

/// The refusal of a walk that named a function whose declaration does not
/// read.
fn undeclared(error: &Error) -> ParamError {
    ParamError::Unsupported(error.to_string())
}
