//! A signature's origin accesses: what its nested-origin decorators and its
//! `__accesses(...)` clause declare, resolved as upstream's
//! `checkAccessesSpec` resolves them, and what the declared contract leaves
//! of a call's default accesses, upstream's `EffectiveCallAccesses`.
//!
//! An argument's own storage and the origins its type names are separate
//! roots: `mut x: Span[Int, o]` refined by `none o` still writes `x`. A set
//! replaces every default access below its root, and a root no set names
//! keeps its defaults.

use super::exclusivity::{ArgumentAccess, ArgumentSlot};
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{AccessEntry, AccessKind, AccessesClause, Decorator, UncheckedAccess};
use mojito_dialect::kgen::param::order::same_origin;
use mojito_dialect::lit::origin::{
    OriginKey, OriginParamId, OwnerId, PayloadIndex, PayloadSeg, binder_origin,
    is_specialized_within, may_overlap, mut_cast, owner_origin, root_and_path, static_mutability,
    step, stepped, uncast, without_subtree,
};
use mojito_dialect::lit::signature::{AccessContract, NestedOriginAccess, OriginAccessSet};
use mojito_dialect::lit::types::{RefPackType, RefType};

/// The signature an `__accesses(...)` clause belongs to.
pub(in crate::checker) struct AccessSignature<'a> {
    /// The binders in scope: an enclosing struct's first, `struct_params`
    /// origin ids of them, then the callable's own.
    pub(in crate::checker) declared: &'a TableParams,
    pub(in crate::checker) struct_params: usize,
    /// `self`'s convention and type.
    pub(in crate::checker) receiver: Option<(Option<ArgConvention>, AstType)>,
    pub(in crate::checker) params: &'a [FnParam],
    /// Each parameter's declared type.
    pub(in crate::checker) types: &'a [AstType],
    pub(in crate::checker) result: AstType,
    /// The origin each argument is stored at, `self`'s first
    /// ([`ImplicitOrigins::storage`]).
    pub(in crate::checker) storage: Vec<Option<OriginKey>>,
}

impl Checker<'_> {
    /// What a signature's `decorators` and `clause` declare of the storage
    /// and origins its callee reaches.
    ///
    /// A body is not checked against its contract yet, so a program's own
    /// function may declare only what the pin does not check either (R3686).
    pub(in crate::checker) fn access_contract(
        &self,
        decorators: &[Decorator],
        clause: Option<&AccessesClause>,
        signature: &AccessSignature<'_>,
    ) -> Result<AccessContract, TypeError> {
        let mut contract = AccessContract {
            nested: nested_access(UncheckedAccess::of_decorators(decorators)),
            sets: Vec::new(),
        };
        let Some(clause) = clause else {
            return Ok(contract);
        };
        let mut specified: Vec<SpecifiedOrigin> = Vec::new();
        for entry in &clause.entries {
            match entry {
                AccessEntry::Unchecked(promise) => {
                    if contract.nested != NestedOriginAccess::UncheckedReadNone {
                        contract.nested = nested_access(Some(*promise));
                    }
                }
                AccessEntry::NestedOrigins { .. } => {
                    return Err(TypeError::InvalidAccesses(
                        "could not find an 'NestedOriginAccess' type".to_string(),
                    ));
                }
                AccessEntry::Origin { access, origin, .. } => {
                    let access = self.specified_access(*access, origin, signature)?;
                    specify(self.ctx, &mut contract.sets, &mut specified, access)?;
                }
            }
        }
        let source = clause.exprs().find_map(|origin| origin.source.as_deref());
        if !contract.sets.is_empty() && !super::overload_support::is_bundled_module_source(source) {
            return Err(TypeError::Unsupported(
                "checking a function's body against the origin accesses it declares is not \
                 supported yet"
                    .to_string(),
            ));
        }
        Ok(contract)
    }

    /// The access one specifier declares, checked as upstream checks it
    /// before it joins its root's set.
    fn specified_access(
        &self,
        access: AccessKind,
        expr: &Expr,
        signature: &AccessSignature<'_>,
    ) -> Result<SpecifiedOrigin, TypeError> {
        let error = |message: &str| Err(TypeError::InvalidAccesses(message.to_string()));
        let Some(root_name) = access_path_root(expr) else {
            return error("access origin must be a name, field, or element path");
        };
        if signature.is_out(root_name) {
            return error(OUT_ARGUMENT);
        }
        if matches!(expr.kind, ExprKind::Identifier(_)) && signature.is_owned(root_name) {
            return error(VAR_ARGUMENT);
        }
        let named = self.access_path(expr, signature)?;
        if named.collected {
            let owned = |argument: AccessArgument| argument.collected && argument.is_owned();
            return error(if signature.arguments().any(owned) {
                VAR_ARGUMENT
            } else {
                "variadic arguments and packs cannot have refined access specifications"
            });
        }
        let Some(origin) = named.origin else {
            return error("access path does not resolve to an origin");
        };
        let origin = uncast(self.ctx, origin);
        let (root, path) = root_and_path(self.ctx, origin);
        if names_opaque_origin(self.ctx, root, &path) {
            return error(
                "access specifications may not use AnyOrigin, origin unions, subtree origins, \
                 or interior origins",
            );
        }
        if !self.reaches_origin(signature, root) {
            return error("access origin is not reachable through any argument");
        }
        let storage = signature.stored_at(self.ctx, root);
        if storage.iter().any(AccessArgument::is_owned) {
            return error(VAR_ARGUMENT);
        }
        let written = |argument: &AccessArgument| argument.convention == Some(ArgConvention::Mut);
        if access == AccessKind::Mut && !storage.iter().all(written) {
            return error("access specification may not expand the argument's default access");
        }
        let allowed = match access {
            AccessKind::None => None,
            AccessKind::Imm => {
                let read = OriginMutSlot::Known(false);
                let origin = mut_cast(self.ctx, origin, read.clone());
                Some(TypedOrigin::new(self.ctx, origin, read))
            }
            AccessKind::Mut => {
                let mutability = signature.binder_mutability(self.ctx, root);
                Some(TypedOrigin::new(self.ctx, origin, mutability))
            }
        };
        Ok(SpecifiedOrigin {
            root,
            path,
            allowed,
        })
    }

    /// What the path `expr` of an access specifier names: argument storage,
    /// or an origin a binder or an argument's type names.
    fn access_path(
        &self,
        expr: &Expr,
        signature: &AccessSignature<'_>,
    ) -> Result<AccessPath, TypeError> {
        if let Some(name) = origin_binder_name(expr) {
            let qualified = !matches!(expr.kind, ExprKind::Identifier(_));
            if !qualified && let Some(argument) = signature.argument(name) {
                return Ok(argument.path());
            }
            if let Some(id) = origin_named(self.ctx, signature.declared, name) {
                if !qualified
                    && !name.starts_with("__")
                    && (id.0 as usize) < signature.struct_params
                {
                    return Err(unqualified_struct_binder(name));
                }
                return Ok(AccessPath::origin(binder_origin(self.ctx, id)));
            }
            if let Some((origin, _)) = OriginDecls::value(self, expr) {
                return Ok(AccessPath::origin(origin));
            }
            return if qualified {
                Ok(AccessPath::default())
            } else {
                Err(TypeError::UndefinedVariable(name.to_string()))
            };
        }
        match &expr.kind {
            ExprKind::Member { object, field } => {
                let base = self.access_path(object, signature)?;
                self.access_member(base, field)
            }
            ExprKind::Index { object, index } => {
                let base = self.access_path(object, signature)?;
                self.access_element(base, index)
            }
            _ => Ok(AccessPath::default()),
        }
    }

    /// Member `field` below `base`: the origin parameter of that name the
    /// base's type declares, or the field's storage.
    fn access_member(&self, base: AccessPath, field: &str) -> Result<AccessPath, TypeError> {
        let Some(ty) = base.ty else {
            return Ok(AccessPath::default());
        };
        let no_such_field = || TypeError::NoSuchField {
            object_type: ty.display(self.printer()).to_string(),
            field: field.to_string(),
        };
        let applied = ty
            .dyn_cast::<StructType>(self.ctx)
            .ok_or_else(no_such_field)?;
        let info = (self.structs.get(applied.symbol.as_str())).ok_or_else(no_such_field)?;
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        if let Some(origin) = (params.params().iter())
            .filter(|param| param.is_origin())
            .zip(applied.args.iter().filter_map(PayloadTyArg::as_origin))
            .find_map(|(param, origin)| (param.pog.name == field).then_some(origin))
        {
            return Ok(AccessPath::origin(origin));
        }
        let (_, field_ty) = info
            .fields
            .iter()
            .find(|(candidate, _)| candidate == field)
            .ok_or_else(no_such_field)?;
        Ok(AccessPath {
            ty: Some(self.substitute_at(*field_ty, info, &applied.args)),
            ..base.projected(self.ctx, PayloadSeg::Field(field.to_string()))
        })
    }

    /// The element `index` subscripts below `base`: a pointer's pointee
    /// under the origin its type names, or a tuple's element. The interior
    /// a collection's subscript returns a reference to is no origin an
    /// access may name.
    fn access_element(&self, base: AccessPath, index: &Expr) -> Result<AccessPath, TypeError> {
        let Some(ty) = base.ty else {
            return Ok(AccessPath::default());
        };
        if let Some(reference) = ty.pointer_lit_ref(self.ctx) {
            let pointee = matches!(index.kind, ExprKind::EmptySubscript);
            return Ok(AccessPath {
                origin: pointee.then_some(reference.origin.origin),
                ty: Some(AstType(reference.referent)),
                ..AccessPath::default()
            });
        }
        let element = ty.tuple_elements(self.ctx).and_then(|elements| {
            let position = usize::try_from(self.ct_int_index(index)?.to_i64()?).ok()?;
            Some((position, *elements.get(position)?))
        });
        let Some((position, element)) = element else {
            return Err(TypeError::Unsupported(format!(
                "an access path through a subscript of '{}'",
                ty.display(self.printer())
            )));
        };
        let position = i64::try_from(position).expect("a tuple position fits an `i64`");
        Ok(AccessPath {
            ty: Some(element),
            ..base.projected(self.ctx, PayloadSeg::Element(PayloadIndex::Known(position)))
        })
    }

    /// Whether an argument of `signature` is stored at or carries the origin
    /// `named`, a result returned in memory being an argument as well.
    fn reaches_origin(&self, signature: &AccessSignature<'_>, named: OriginKey) -> bool {
        !signature.stored_at(self.ctx, named).is_empty()
            || (signature.arguments()).any(|argument| self.names_origin(argument.ty, named))
            || (self.names_origin(signature.result, named) && self.memory_only(signature.result))
    }

    /// Whether `ty` names `origin` or a projection of it.
    fn names_origin(&self, ty: AstType, origin: OriginKey) -> bool {
        let is_named = |named: OriginKey| {
            let (root, _) = root_and_path(self.ctx, uncast(self.ctx, named));
            same_origin(self.ctx, root, origin)
        };
        ty.mentions(self.ctx, &|candidate| {
            if let Some(held) = candidate.dyn_cast::<StructType>(self.ctx) {
                return held.args.iter().any(
                    |argument| matches!(argument, PayloadTyArg::Origin { origin, .. } if is_named(*origin)),
                );
            }
            candidate
                .dyn_cast::<RefType>(self.ctx)
                .map(|held| held.origin.clone())
                .or_else(|| {
                    candidate
                        .dyn_cast::<RefPackType>(self.ctx)
                        .map(|held| held.origin.clone())
                })
                .is_some_and(|held| is_named(held.origin))
        })
    }

    /// `set`, of the callee `references` are of, at one call: its root and
    /// accesses as the caller's places, argument storage read off the call's
    /// own `accesses`.
    pub(super) fn specialized_access_set(
        &self,
        set: &OriginAccessSet,
        references: &CallReferences,
        accesses: &[ArgumentAccess],
    ) -> SpecializedAccessSet {
        SpecializedAccessSet {
            storage: matches!(
                set.root.get(self.ctx),
                OriginPayload::Implicit { depth: 0, .. }
            ),
            root: self
                .access_places(set.root, None, (references, accesses))
                .into_iter()
                .map(|(place, _)| place)
                .collect(),
            accesses: set
                .accesses
                .iter()
                .flat_map(|access| {
                    let mutable = access.mutability(self.ctx).and_then(|slot| slot.known());
                    self.access_places(access.origin, mutable, (references, accesses))
                        .into_iter()
                        .map(move |(place, written)| {
                            (
                                without_subtree(self.ctx, place),
                                written && mutable != Some(false),
                            )
                        })
                })
                .collect(),
        }
    }

    /// The caller places the contract origin `origin` names at a call, each
    /// with whether an access of it may write. An implicit origin is the
    /// storage of the argument whose own it is.
    fn access_places(
        &self,
        origin: OriginKey,
        mutable: Option<bool>,
        (references, accesses): (&CallReferences, &[ArgumentAccess]),
    ) -> Vec<(OriginKey, bool)> {
        let (root, path) = root_and_path(self.ctx, uncast(self.ctx, origin));
        let OriginPayload::Implicit { depth: 0, index } = root.get(self.ctx) else {
            return self.origin_places(origin, mutable);
        };
        let slot = (references.owner(*index)).map(|argument| match argument {
            CalleeArgument::Receiver => ArgumentSlot::Receiver,
            CalleeArgument::Regular(at) => ArgumentSlot::Parameter(at),
        });
        (accesses.iter())
            .filter(|access| slot.is_some() && access.slot == slot)
            .flat_map(|access| access.own.iter().copied())
            .map(|(place, written)| {
                (
                    stepped(self.ctx, place, path.iter().cloned()),
                    mutable.unwrap_or(written),
                )
            })
            .collect()
    }
}

/// `contract` with the callee's origin binders bound as `bound` binds them.
pub(in crate::checker) fn bind_access_contract(
    ctx: &Context,
    contract: &AccessContract,
    bound: &dyn Fn(OriginParamId) -> Option<OriginKey>,
) -> AccessContract {
    let sets = (contract.sets.iter())
        .map(|set| OriginAccessSet {
            root: substitute_origin_params(ctx, set.root, bound),
            accesses: (set.accesses.iter())
                .map(|access| TypedOrigin {
                    origin: substitute_origin_params(ctx, access.origin, bound),
                    ty: access.ty,
                })
                .collect(),
        })
        .collect();
    AccessContract {
        nested: contract.nested,
        sets,
    }
}

/// An [`OriginAccessSet`] at one call.
pub(super) struct SpecializedAccessSet {
    /// The set refines an argument's own storage, not an origin the
    /// argument types name.
    pub(super) storage: bool,
    pub(super) root: Vec<OriginKey>,
    pub(super) accesses: Vec<(OriginKey, bool)>,
}

/// Replace the default `accesses` below each set's root with the set's own.
///
/// A storage set replaces the storage of the one argument its root is
/// attributed to, and any other set what every argument's type carries
/// below its root. The set's accesses follow the defaults, which orders the
/// pair a conflict names, and are that one argument's: the first
/// whose declared type carries the root, else the first whose own place or
/// bound type does, as upstream's `findArgumentIndex` picks it. Two
/// arguments naming one variable therefore leave a refinement of the
/// second on the first.
pub(super) fn refine_accesses(
    ctx: &Context,
    accesses: &mut Vec<ArgumentAccess>,
    sets: &[SpecializedAccessSet],
) {
    let attributed: Vec<Option<usize>> = sets
        .iter()
        .map(|set| {
            let reaches = |places: &[OriginKey]| {
                places.iter().any(|place| {
                    set.root
                        .iter()
                        .any(|root| is_within(ctx, *place, *root) || is_within(ctx, *root, *place))
                })
            };
            accesses
                .iter()
                .position(|access| reaches(&access.declared))
                .or_else(|| accesses.iter().position(|access| reaches(&access.reached)))
        })
        .collect();
    for (set, argument) in sets.iter().zip(attributed) {
        if let Some(argument) = argument.filter(|_| set.storage) {
            accesses[argument].own.clear();
        } else {
            for access in &mut *accesses {
                access.carried.retain(|(place, _)| {
                    !set.root.iter().any(|root| is_within(ctx, *place, *root))
                });
            }
        }
        if let Some(argument) = argument {
            let (own, carried) = if set.storage {
                (set.accesses.clone(), Vec::new())
            } else {
                (Vec::new(), set.accesses.clone())
            };
            let explicit = ArgumentAccess {
                name: accesses[argument].name.clone(),
                slot: accesses[argument].slot,
                own,
                carried,
                ..ArgumentAccess::default()
            };
            accesses.push(explicit);
        }
    }
}

const VAR_ARGUMENT: &str =
    "'var' arguments are always mutable and cannot have refined access specifications";
const OUT_ARGUMENT: &str = "'out' arguments cannot have refined access specifications";

/// One argument as an access specifier reads it.
struct AccessArgument {
    convention: Option<ArgConvention>,
    ty: AstType,
    /// The origin of its storage; `None` for one a collector gathers, the
    /// named result, and one held in a register.
    storage: Option<OriginKey>,
    collected: bool,
}

impl AccessArgument {
    const fn is_owned(&self) -> bool {
        matches!(
            self.convention,
            Some(ArgConvention::Var | ArgConvention::Deinit)
        )
    }

    /// The path the argument is: its storage, which an argument held in a
    /// register has none of.
    const fn path(&self) -> AccessPath {
        AccessPath {
            origin: self.storage,
            collected: self.collected,
            ty: Some(self.ty),
        }
    }
}

impl AccessSignature<'_> {
    fn arguments(&self) -> impl Iterator<Item = AccessArgument> + '_ {
        let mut storage = self.storage.iter().copied();
        let receiver = self.receiver.map(|(convention, ty)| AccessArgument {
            convention,
            ty,
            storage: storage.next().flatten(),
            collected: false,
        });
        receiver
            .into_iter()
            .chain(self.params.iter().zip(self.types).map(move |(param, ty)| {
                let regular = is_regular_argument(param);
                AccessArgument {
                    convention: param.convention,
                    ty: *ty,
                    storage: regular.then(|| storage.next().flatten()).flatten(),
                    collected: param.kind != mojito_ast::ast::ParamKind::Regular,
                }
            }))
    }

    fn argument(&self, name: &str) -> Option<AccessArgument> {
        let position = if name == "self" && self.receiver.is_some() {
            0
        } else {
            usize::from(self.receiver.is_some())
                + self.params.iter().position(|param| param.name == name)?
        };
        self.arguments().nth(position)
    }

    fn is_out(&self, name: &str) -> bool {
        self.argument(name)
            .is_some_and(|argument| argument.convention == Some(ArgConvention::Out))
    }

    fn is_owned(&self, name: &str) -> bool {
        self.argument(name)
            .is_some_and(|argument| !argument.collected && argument.is_owned())
    }

    /// The arguments stored at `root`.
    fn stored_at(&self, ctx: &Context, root: OriginKey) -> Vec<AccessArgument> {
        self.arguments()
            .filter(|argument| {
                (argument.storage).is_some_and(|storage| same_origin(ctx, storage, root))
            })
            .collect()
    }

    /// How mutable a `mut` access of `root` is: an argument's own storage is
    /// written, and an origin parameter is what its `mut=` binder decides at
    /// each call.
    fn binder_mutability(&self, ctx: &Context, root: OriginKey) -> OriginMutSlot {
        let decided = match root.get(ctx) {
            OriginPayload::Implicit { depth: 0, .. } => Some(OriginMutSlot::Known(true)),
            OriginPayload::Binder(id) => {
                let declared = self.declared.generator(ctx);
                (DeclaredParams::new(ctx, &declared).origin(*id))
                    .and_then(|param| param.declared_mutability(ctx))
            }
            _ => static_mutability(ctx, root).map(OriginMutSlot::Known),
        };
        decided.unwrap_or_else(|| OriginMutSlot::unsolved(ctx))
    }
}

/// What a path of an access specifier names.
#[derive(Default)]
struct AccessPath {
    /// `None` for a value held in a register, and for what is no origin.
    origin: Option<OriginKey>,
    /// The type of the value the path names, when it names one.
    ty: Option<AstType>,
    /// It starts at an argument a collector gathers, or at the collector.
    collected: bool,
}

impl AccessPath {
    fn origin(origin: OriginKey) -> Self {
        Self {
            origin: Some(origin),
            ..Self::default()
        }
    }

    /// The path one `segment` below this one.
    fn projected(self, ctx: &Context, segment: PayloadSeg) -> Self {
        Self {
            origin: self.origin.map(|origin| step(ctx, origin, segment)),
            ..self
        }
    }
}

/// One specifier's origin, as its root and the path below it.
struct SpecifiedOrigin {
    root: OriginKey,
    path: Vec<PayloadSeg>,
    /// The access it allows; `None` for `none`.
    allowed: Option<TypedOrigin>,
}

/// Add `access` to its root's set, unless a specifier of `specified`
/// already covers storage it reaches.
fn specify(
    ctx: &Context,
    sets: &mut Vec<OriginAccessSet>,
    specified: &mut Vec<SpecifiedOrigin>,
    access: SpecifiedOrigin,
) -> Result<(), TypeError> {
    // Paths compare below one owner, whatever root they share.
    let place =
        |path: &[PayloadSeg]| stepped(ctx, owner_origin(ctx, OwnerId(0)), path.iter().cloned());
    if specified.iter().any(|earlier| {
        same_origin(ctx, earlier.root, access.root)
            && may_overlap(ctx, place(&earlier.path), place(&access.path)).is_some()
    }) {
        return Err(TypeError::InvalidAccesses(
            "overlapping origin access specifications".to_string(),
        ));
    }
    let index = sets
        .iter()
        .position(|set| same_origin(ctx, set.root, access.root))
        .unwrap_or_else(|| {
            sets.push(OriginAccessSet {
                root: access.root,
                accesses: Vec::new(),
            });
            sets.len() - 1
        });
    sets[index].accesses.extend(access.allowed.clone());
    specified.push(access);
    Ok(())
}

const fn nested_access(promise: Option<UncheckedAccess>) -> NestedOriginAccess {
    match promise {
        None => NestedOriginAccess::Unrestricted,
        Some(UncheckedAccess::ReadOnly) => NestedOriginAccess::UncheckedReadOnly,
        Some(UncheckedAccess::ReadNone) => NestedOriginAccess::UncheckedReadNone,
    }
}

/// The name an access path's field and element projections start from.
fn access_path_root(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name),
        ExprKind::Member { object, .. } | ExprKind::Index { object, .. } => {
            access_path_root(object)
        }
        _ => None,
    }
}

/// Whether an access specifier may not name the origin `path` below `root`.
fn names_opaque_origin(ctx: &Context, root: OriginKey, path: &[PayloadSeg]) -> bool {
    matches!(
        root.get(ctx),
        OriginPayload::Any(_) | OriginPayload::Union(_)
    ) || path
        .iter()
        .any(|segment| matches!(segment, PayloadSeg::Interior(_) | PayloadSeg::Subtree))
}

/// Whether `place` is `root` or a field or element projection of it,
/// upstream's `isSpecializedOriginWithin`. A `_subtree` root is itself
/// alone.
fn is_within(ctx: &Context, place: OriginKey, root: OriginKey) -> bool {
    same_origin(ctx, without_subtree(ctx, place), without_subtree(ctx, root))
        || is_specialized_within(ctx, place, root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_dialect::lit::origin::{PayloadSeg, owner_origin, step};

    const X: OwnerId = OwnerId(1);
    const Y: OwnerId = OwnerId(2);

    fn field(ctx: &Context, root: OwnerId, name: &str) -> OriginKey {
        step(ctx, whole(ctx, root), PayloadSeg::Field(name.to_string()))
    }

    fn whole(ctx: &Context, root: OwnerId) -> OriginKey {
        owner_origin(ctx, root)
    }

    /// A `mut` argument stored at `place`.
    fn stored(index: usize, place: OriginKey) -> ArgumentAccess {
        ArgumentAccess {
            slot: Some(ArgumentSlot::Parameter(index)),
            reached: vec![place],
            own: vec![(place, true)],
            ..ArgumentAccess::default()
        }
    }

    /// An argument whose bound type carries `place`, mutably.
    fn carrying(index: usize, place: OriginKey) -> ArgumentAccess {
        ArgumentAccess {
            slot: Some(ArgumentSlot::Parameter(index)),
            reached: vec![place],
            carried: vec![(place, true)],
            ..ArgumentAccess::default()
        }
    }

    fn paths(accesses: &[ArgumentAccess]) -> Vec<(usize, OriginKey, bool)> {
        accesses
            .iter()
            .flat_map(|access| {
                let Some(ArgumentSlot::Parameter(index)) = access.slot else {
                    panic!("every argument here is a parameter");
                };
                access
                    .paths()
                    .map(move |(place, mutable)| (index, *place, *mutable))
            })
            .collect()
    }

    #[test]
    fn a_storage_set_replaces_its_arguments_storage_alone() {
        let ctx = &Context::new();
        let mut accesses = vec![stored(0, whole(ctx, X)), stored(1, field(ctx, X, "b"))];
        refine_accesses(
            ctx,
            &mut accesses,
            &[SpecializedAccessSet {
                storage: true,
                root: vec![whole(ctx, X)],
                accesses: vec![(field(ctx, X, "a"), true)],
            }],
        );
        assert_eq!(
            paths(&accesses),
            [(1, field(ctx, X, "b"), true), (0, field(ctx, X, "a"), true)]
        );
    }

    #[test]
    fn a_named_origins_set_replaces_what_every_argument_carries_of_it() {
        let ctx = &Context::new();
        let mut accesses = vec![
            carrying(0, whole(ctx, X)),
            carrying(1, field(ctx, X, "a")),
            carrying(2, whole(ctx, Y)),
            stored(3, whole(ctx, X)),
        ];
        refine_accesses(
            ctx,
            &mut accesses,
            &[SpecializedAccessSet {
                storage: false,
                root: vec![whole(ctx, X)],
                accesses: vec![(whole(ctx, X), false)],
            }],
        );
        assert_eq!(
            paths(&accesses),
            [
                (2, whole(ctx, Y), true),
                (3, whole(ctx, X), true),
                (0, whole(ctx, X), false)
            ]
        );
    }

    #[test]
    fn a_set_belongs_to_the_first_argument_reaching_its_root() {
        let ctx = &Context::new();
        let set = || SpecializedAccessSet {
            storage: true,
            root: vec![whole(ctx, X)],
            accesses: Vec::new(),
        };
        let mut accesses = vec![stored(0, whole(ctx, X)), stored(1, whole(ctx, X))];
        refine_accesses(ctx, &mut accesses, &[set(), set()]);
        assert_eq!(paths(&accesses), [(1, whole(ctx, X), true)]);

        let mut accesses = vec![stored(0, whole(ctx, X)), stored(1, whole(ctx, X))];
        accesses[1].declared = vec![whole(ctx, X)];
        refine_accesses(ctx, &mut accesses, &[set()]);
        assert_eq!(paths(&accesses), [(0, whole(ctx, X), true)]);
    }
}
