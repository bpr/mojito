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
use mojito_ast::ast::{
    AccessEntry, AccessKind, AccessesClause, DeclaredParam, Decorator, UncheckedAccess,
};
use mojito_dialect::kgen::param::order::same_origin;
use mojito_dialect::lit::origin::{
    OriginKey, OriginParamId, OwnerId, is_specialized_within, stepped, uncast, without_subtree,
};
use mojito_dialect::lit::types::{RefPackType, RefType};
use mojito_types::origin::{
    AccessContract, ElementIndex, NestedOriginAccess, Origin, OriginAccess, OriginAccessSet,
    OriginPlace, OriginSeg, SigOrigin,
};

/// The signature an `__accesses(...)` clause belongs to.
pub(in crate::checker) struct AccessSignature<'a> {
    /// The binders in scope: an enclosing struct's first, `struct_params`
    /// origin ids of them, then the callable's own.
    pub(in crate::checker) declared: &'a TableParams,
    pub(in crate::checker) struct_params: usize,
    /// `self`'s convention, `ref` clause, and type.
    pub(in crate::checker) receiver: Option<(
        Option<ArgConvention>,
        Option<&'a mojito_ast::ast::OriginSpec>,
        AstType,
    )>,
    pub(in crate::checker) params: &'a [FnParam],
    /// Each parameter's declared type.
    pub(in crate::checker) types: &'a [AstType],
    pub(in crate::checker) result: AstType,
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
                    specify(&mut contract.sets, &mut specified, access)?;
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
        if signature.is_out(self.ctx, root_name) {
            return error(OUT_ARGUMENT);
        }
        if matches!(expr.kind, ExprKind::Identifier(_)) && signature.is_owned(self.ctx, root_name) {
            return error(VAR_ARGUMENT);
        }
        let Some(origin) = self.access_path(expr, signature)?.origin else {
            return error("access path does not resolve to an origin");
        };
        let (root, path) = split_projection(origin);
        if names_opaque_origin(&root, &path) {
            return error(
                "access specifications may not use AnyOrigin, origin unions, subtree origins, \
                 or interior origins",
            );
        }
        if let SigOrigin::Bound(named) = &root
            && !self.reaches_origin(signature, named)
        {
            return error("access origin is not reachable through any argument");
        }
        let storage = signature.stored_at(self.ctx, &root);
        if storage.iter().any(|argument| argument.owned) {
            return error(VAR_ARGUMENT);
        }
        if storage.iter().any(|argument| argument.collected) {
            return error("variadic arguments and packs cannot have refined access specifications");
        }
        if access == AccessKind::Mut && storage.iter().any(|argument| !argument.written) {
            return error("access specification may not expand the argument's default access");
        }
        let mutable = match access {
            AccessKind::None | AccessKind::Imm => Some(false),
            AccessKind::Mut => signature.binder_mutability(self.ctx, &root),
        };
        let allowed = (access != AccessKind::None).then(|| OriginAccess {
            origin: path.iter().cloned().fold(root.clone(), project),
            mutable,
        });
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
            if !qualified && let Some(argument) = self.access_argument(name, signature) {
                return Ok(argument);
            }
            if let Some(id) = origin_named(self.ctx, signature.declared, name) {
                if !qualified
                    && !name.starts_with("__")
                    && (id.0 as usize) < signature.struct_params
                {
                    return Err(unqualified_struct_binder(name));
                }
                return Ok(AccessPath::origin(Origin::Param(id)));
            }
            if let Some((origin, _)) = OriginDecls::value(self, expr) {
                return held(self.seam.origin(origin)).map(AccessPath::origin);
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

    /// The path argument `name` is: its storage, which an argument held in
    /// a register has none of, or the binder its `ref` clause names.
    fn access_argument(&self, name: &str, signature: &AccessSignature<'_>) -> Option<AccessPath> {
        let argument = signature.argument(self.ctx, name)?;
        let held_in_register = match argument.convention {
            None | Some(ArgConvention::Imm) => self.borrowed_in_register(argument.ty),
            Some(ArgConvention::Var | ArgConvention::Deinit) => !self.memory_only(argument.ty),
            Some(ArgConvention::Mut | ArgConvention::Ref | ArgConvention::Out) => false,
        };
        let held_in_register = held_in_register && !argument.collected;
        Some(AccessPath {
            origin: (!held_in_register).then_some(argument.storage),
            ty: Some(argument.ty),
        })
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
            return held(self.seam.origin(uncast(self.ctx, origin))).map(AccessPath::origin);
        }
        let (_, field_ty) = info
            .fields
            .iter()
            .find(|(candidate, _)| candidate == field)
            .ok_or_else(no_such_field)?;
        Ok(AccessPath {
            origin: base
                .origin
                .map(|origin| project(origin, OriginSeg::Field(field.to_string()))),
            ty: Some(self.substitute_at(*field_ty, info, &applied.args)),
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
            let origin = matches!(index.kind, ExprKind::EmptySubscript)
                .then(|| held(self.seam.origin(uncast(self.ctx, reference.origin.origin))))
                .transpose()?;
            return Ok(AccessPath {
                origin: origin.map(SigOrigin::Bound),
                ty: Some(AstType(reference.referent)),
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
            origin: base
                .origin
                .map(|origin| project(origin, OriginSeg::Element(ElementIndex::Known(position)))),
            ty: Some(element),
        })
    }

    /// Whether an argument of `signature` carries the origin `named`, a
    /// result returned in memory being an argument as well.
    fn reaches_origin(&self, signature: &AccessSignature<'_>, named: &Origin) -> bool {
        signature.arguments(self.ctx).any(|argument| {
            argument.storage == SigOrigin::Bound(named.clone())
                || self.names_origin(argument.ty, named)
        }) || (self.names_origin(signature.result, named) && self.memory_only(signature.result))
    }

    /// Whether `ty` names `origin` or a projection of it.
    fn names_origin(&self, ty: AstType, origin: &Origin) -> bool {
        let is_named = |named: OriginKey| {
            self.seam
                .origin(named)
                .is_ok_and(|named| named.uncast().projection_base() == origin)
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

    /// `set` at one call: its root and accesses as the caller's places,
    /// argument storage read off the call's own `accesses`.
    pub(super) fn specialized_access_set(
        &self,
        set: &OriginAccessSet,
        accesses: &[ArgumentAccess],
    ) -> SpecializedAccessSet {
        SpecializedAccessSet {
            storage: !matches!(set.root, SigOrigin::Bound(_)),
            root: self
                .access_places(&set.root, None, accesses)
                .into_iter()
                .map(|(place, _)| place)
                .collect(),
            accesses: set
                .accesses
                .iter()
                .flat_map(|access| {
                    self.access_places(&access.origin, access.mutable, accesses)
                        .into_iter()
                        .map(|(place, mutable)| {
                            (
                                without_subtree(self.ctx, place),
                                mutable && access.mutable != Some(false),
                            )
                        })
                })
                .collect(),
        }
    }

    /// The caller places the contract origin `origin` names at a call, each
    /// with whether an access of it may write.
    fn access_places(
        &self,
        origin: &SigOrigin,
        mutable: Option<bool>,
        accesses: &[ArgumentAccess],
    ) -> Vec<(OriginKey, bool)> {
        let stored = |slot: ArgumentSlot| {
            accesses
                .iter()
                .filter(|access| access.slot == Some(slot))
                .flat_map(|access| access.own.iter().copied())
                .map(|(place, written)| (place, mutable.unwrap_or(written)))
                .collect()
        };
        match origin {
            SigOrigin::Self_ => stored(ArgumentSlot::Receiver),
            SigOrigin::Param(index) => stored(ArgumentSlot::Parameter(*index)),
            SigOrigin::Bound(origin) => self
                .seam
                .origin_key(origin)
                .map_or_else(|_| Vec::new(), |origin| self.origin_places(origin, mutable)),
            SigOrigin::Projected(base, path) => {
                let places = self.access_places(base, mutable, accesses);
                let Ok(path) = self.seam.path_steps(path) else {
                    return Vec::new();
                };
                (places.into_iter())
                    .map(|(place, written)| {
                        (stepped(self.ctx, place, path.iter().cloned()), written)
                    })
                    .collect()
            }
            SigOrigin::Static
            | SigOrigin::Untracked { .. }
            | SigOrigin::UnsafeAny { .. }
            | SigOrigin::Union(_)
            | SigOrigin::Infer
            | SigOrigin::Carried(_) => Vec::new(),
        }
    }
}

/// `contract` with the callee's origin binders bound as `bound` binds them.
///
/// # Errors
///
/// What [`Seam`] refuses.
pub(in crate::checker) fn bind_access_contract(
    seam: &Seam<'_>,
    contract: &AccessContract,
    bound: &dyn Fn(OriginParamId) -> Option<OriginKey>,
) -> Result<AccessContract, TypeError> {
    fn bind(
        seam: &Seam<'_>,
        origin: &SigOrigin,
        bound: &dyn Fn(OriginParamId) -> Option<OriginKey>,
    ) -> Result<SigOrigin, String> {
        Ok(match origin {
            SigOrigin::Bound(origin) => {
                let origin = seam.origin_key(origin)?;
                SigOrigin::Bound(seam.origin(substitute_origin_params(
                    seam.ctx(),
                    origin,
                    bound,
                ))?)
            }
            SigOrigin::Projected(base, path) => {
                SigOrigin::Projected(Box::new(bind(seam, base, bound)?), path.clone())
            }
            other => other.clone(),
        })
    }
    let sets = (contract.sets.iter())
        .map(|set| {
            let accesses = (set.accesses.iter())
                .map(|access| {
                    Ok(OriginAccess {
                        origin: bind(seam, &access.origin, bound)?,
                        mutable: access.mutable,
                    })
                })
                .collect::<Result<_, String>>()?;
            Ok(OriginAccessSet {
                root: bind(seam, &set.root, bound)?,
                accesses,
            })
        })
        .collect::<Result<_, String>>();
    Ok(AccessContract {
        nested: contract.nested,
        sets: held(sets)?,
    })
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
    /// Its storage, or the binder its `ref` clause names.
    storage: SigOrigin,
    collected: bool,
}

/// An argument whose storage a specifier refines.
struct StorageArgument {
    owned: bool,
    collected: bool,
    /// The default access of its convention writes.
    written: bool,
}

impl AccessSignature<'_> {
    fn arguments<'s>(&'s self, ctx: &'s Context) -> impl Iterator<Item = AccessArgument> + 's {
        let storage = |clause: Option<&mojito_ast::ast::OriginSpec>, own| {
            clause_origins(ctx, clause.map(Vec::as_slice), self.declared)
                .and_then(|origins| match &*origins {
                    [origin] => origin_named(ctx, self.declared, origin_binder_name(origin)?),
                    _ => None,
                })
                .map_or(own, |id| SigOrigin::Bound(Origin::Param(id)))
        };
        let receiver = self
            .receiver
            .map(|(convention, clause, ty)| AccessArgument {
                convention,
                ty,
                storage: storage(clause, SigOrigin::Self_),
                collected: false,
            });
        let mut regular = 0;
        receiver
            .into_iter()
            .chain(self.params.iter().zip(self.types).map(move |(param, ty)| {
                let collected = param.kind != mojito_ast::ast::ParamKind::Regular;
                let index = regular;
                regular += usize::from(!collected && !param.is_named_result());
                AccessArgument {
                    convention: param.convention,
                    ty: *ty,
                    storage: if collected {
                        SigOrigin::Infer
                    } else {
                        storage(param.origin.as_ref(), SigOrigin::Param(index))
                    },
                    collected,
                }
            }))
    }

    fn argument(&self, ctx: &Context, name: &str) -> Option<AccessArgument> {
        let position = if name == "self" && self.receiver.is_some() {
            0
        } else {
            usize::from(self.receiver.is_some())
                + self.params.iter().position(|param| param.name == name)?
        };
        self.arguments(ctx).nth(position)
    }

    fn is_out(&self, ctx: &Context, name: &str) -> bool {
        self.argument(ctx, name)
            .is_some_and(|argument| argument.convention == Some(ArgConvention::Out))
    }

    fn is_owned(&self, ctx: &Context, name: &str) -> bool {
        self.argument(ctx, name).is_some_and(|argument| {
            !argument.collected
                && matches!(
                    argument.convention,
                    Some(ArgConvention::Var | ArgConvention::Deinit)
                )
        })
    }

    /// The arguments whose own storage `root` is.
    fn stored_at(&self, ctx: &Context, root: &SigOrigin) -> Vec<StorageArgument> {
        self.arguments(ctx)
            .filter(|argument| argument.storage == *root)
            .map(|argument| StorageArgument {
                owned: matches!(
                    argument.convention,
                    Some(ArgConvention::Var | ArgConvention::Deinit)
                ),
                collected: argument.collected,
                written: argument.convention == Some(ArgConvention::Mut),
            })
            .collect()
    }

    /// Whether a `mut` access of `root` writes, `None` when its `mut=`
    /// binder decides at each call.
    fn binder_mutability(&self, ctx: &Context, root: &SigOrigin) -> Option<bool> {
        let SigOrigin::Bound(origin) = root else {
            return Some(true);
        };
        let Origin::Param(id) = origin else {
            return origin.static_mutability();
        };
        let declared = self.declared.generator(ctx);
        (DeclaredParams::new(ctx, &declared).origin(id.0)?)
            .declared_mutability(ctx)?
            .known()
    }
}

/// What a path of an access specifier names.
#[derive(Default)]
struct AccessPath {
    /// `None` for a value held in a register, and for what is no origin.
    origin: Option<SigOrigin>,
    /// The type of the value the path names, when it names one.
    ty: Option<AstType>,
}

impl AccessPath {
    const fn origin(origin: Origin) -> Self {
        Self {
            origin: Some(SigOrigin::Bound(origin)),
            ty: None,
        }
    }
}

/// One specifier's origin, as its root and the path below it.
struct SpecifiedOrigin {
    root: SigOrigin,
    path: Vec<OriginSeg>,
    /// The access it allows; `None` for `none`.
    allowed: Option<OriginAccess>,
}

/// Add `access` to its root's set, unless a specifier of `specified`
/// already covers storage it reaches.
fn specify(
    sets: &mut Vec<OriginAccessSet>,
    specified: &mut Vec<SpecifiedOrigin>,
    access: SpecifiedOrigin,
) -> Result<(), TypeError> {
    let place = |path: &[OriginSeg]| OriginPlace {
        root: OwnerId(0),
        path: path.to_vec(),
    };
    if specified.iter().any(|earlier| {
        earlier.root == access.root
            && place(&earlier.path)
                .may_overlap(&place(&access.path))
                .is_some()
    }) {
        return Err(TypeError::InvalidAccesses(
            "overlapping origin access specifications".to_string(),
        ));
    }
    let index = sets
        .iter()
        .position(|set| set.root == access.root)
        .unwrap_or_else(|| {
            sets.push(OriginAccessSet {
                root: access.root.clone(),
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

fn project(origin: SigOrigin, segment: OriginSeg) -> SigOrigin {
    match origin {
        SigOrigin::Projected(base, mut path) => {
            path.push(segment);
            SigOrigin::Projected(base, path)
        }
        base => SigOrigin::Projected(Box::new(base), vec![segment]),
    }
}

/// `origin` as the origin its projections start from and their path.
fn split_projection(origin: SigOrigin) -> (SigOrigin, Vec<OriginSeg>) {
    match origin {
        SigOrigin::Projected(base, path) => {
            let (root, mut below) = split_projection(*base);
            below.extend(path);
            (root, below)
        }
        SigOrigin::Bound(Origin::Projected(base, path)) => (SigOrigin::Bound(*base), path),
        other => (other, Vec::new()),
    }
}

/// Whether an access specifier may not name the origin `path` below `root`.
fn names_opaque_origin(root: &SigOrigin, path: &[OriginSeg]) -> bool {
    matches!(
        root,
        SigOrigin::Bound(Origin::UnsafeAny { .. } | Origin::Union(_))
    ) || path
        .iter()
        .any(|segment| matches!(segment, OriginSeg::Interior(_) | OriginSeg::Subtree))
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
