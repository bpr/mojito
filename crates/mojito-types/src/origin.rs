//! Canonical checked representation for origins and reference permissions.
//!
//! Source origin clauses are expressions because the parser must preserve
//! syntax it cannot resolve. Past the checker boundary, origins use stable
//! binding identities and deliberately lose source names.

use std::cmp::Ordering;

use crate::types::LitOriginMut;
use mojito_ast::lang_items::LangItem;

/// Stable identity of a value binding in one checker run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OwnerId(pub u32);

/// An owner is one check's numbering, so no encoding carries one outside
/// [`encoding_packaged_owners`]: writing a value that holds one fails,
/// naming why.
impl serde::Serialize for OwnerId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if OWNERS_ENCODE.get() {
            return serializer.serialize_u32(self.0);
        }
        Err(serde::ser::Error::custom(format!(
            "binding owner {} is local to one check",
            self.0
        )))
    }
}

impl<'de> serde::Deserialize<'de> for OwnerId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if OWNERS_ENCODE.get() {
            return u32::deserialize(deserializer).map(Self);
        }
        Err(serde::de::Error::custom(
            "a binding owner is local to one check",
        ))
    }
}

/// Run `f` with [`OwnerId`]'s encoding permitted: inside it an owner
/// encodes and decodes as its bare number.
///
/// A package's bodies carry the package build's binding owners in their types
/// verbatim, spelled `$v<n>`; only the package's body records are written and
/// read under this permit, and the Pliron dialect census
/// (`examples/dialect_census.rs`) encodes under it to compare a round-tripped
/// type's bytes with the original's.
pub fn encoding_packaged_owners<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            OWNERS_ENCODE.set(self.0);
        }
    }
    let _restore = Restore(OWNERS_ENCODE.replace(true));
    f()
}

/// Stable identity of a declared or inferred origin parameter.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct OriginParamId(pub u32);

impl OriginParamId {
    /// The implicit origin upstream gives a callable's heterogeneous
    /// collector (`*args: *Ts`), above every declared binder's index: the
    /// collector's `VariadicPack[origin=args, ...]` type carries it, so an
    /// element reference (`args[i]`, `ref[Self.origin]`) names it
    /// (`args.origin`) rather than any binder the callable declares. A
    /// callable has at most one positional collector, so one id serves.
    #[must_use]
    pub const fn pack_binder() -> Self {
        Self(Self::PACK_BINDER_ID)
    }

    /// Whether this is [`Self::pack_binder`].
    #[must_use]
    pub const fn is_pack_binder(self) -> bool {
        self.0 == Self::PACK_BINDER_ID
    }

    const PACK_BINDER_ID: u32 = 1 << 17;
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
/// One projection step within an origin-tracked place.
pub enum OriginSeg {
    /// A named struct field.
    Field(String),
    /// An index whose value is not part of the static origin identity.
    AnyIndex,
    /// A direct element of an inline aggregate (a tuple, a variadic pack),
    /// upstream's `#lit.origin.element<base, index>`
    /// (`o._get_element[index]`). Like a field it is part of the base value
    /// itself: two elements are distinct when their indices are two closed
    /// values, while two different symbolic indices may select one element
    /// ([`OriginPlace::may_overlap`]). Liveness and initialization treat an
    /// element access as one of the whole base.
    Element(ElementIndex),
    /// Storage owned behind a container, identified by a compile-time tag.
    ///
    /// Unlike `AnyIndex`, an interior segment denotes an invalidation domain:
    /// mutating its base starts a new generation without making ordinary reads
    /// of the base conflict with references into the old generation.
    Interior(InteriorTag),
    /// The conservative subtree form (`origin._subtree`): the base place or
    /// any origin formed by field/interior projections beneath it. Always the
    /// terminal segment of a path. For overlap it is a wildcard over every
    /// descendant, and unlike `Interior` its generation is invalidated by a
    /// mutation anywhere at or below the base — including a write through the
    /// subtree reference itself, which self-invalidates after its first write.
    Subtree,
}

/// The compile-time operand of an origin projection: upstream's
/// `#lit.interior.origin` tag ([`InteriorTag`]) or `#lit.origin.element`
/// index ([`ElementIndex`]).
///
/// The operand reads a closed value, or a parameter only an instantiation
/// decides.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum ProjectionOperand<K> {
    Known(K),
    /// The parameter expression the operand reads (a binder `name`), never
    /// a closed one: [`ProjectionOperand::of`] makes one `Known`.
    Expr(crate::param_expr::ParamExpr),
    /// In a callable contract ([`SigOrigin`]): the declared binder at this
    /// index, which no pack's implicit list binder takes a slot in, and which
    /// a call substitutes with its argument. A contract names its binder by
    /// index so contracts compare across independently named declarations.
    Binder(usize),
}

/// The tag of an interior projection, upstream's `#lit.interior.origin`
/// tag operand: `o._get_owned_interior[name]` reads `name.value`, a closed
/// string or a `StringLiteral` parameter.
pub type InteriorTag = ProjectionOperand<String>;

/// The index of an element projection, upstream's `#lit.origin.element`
/// index operand: `o._get_element[index]` reads `index.__mlir_index__()`,
/// a closed `Int` or an `Int` parameter.
pub type ElementIndex = ProjectionOperand<i64>;

/// The closed value a [`ProjectionOperand`] holds.
pub trait ProjectionKey: Clone + std::fmt::Display {
    /// The member whose operand this is, for diagnostics.
    const MEMBER: &'static str;
    /// The operand's declared type.
    const TYPE: LangItem;

    /// The closed operand `constant` is, `None` for a value of another type.
    fn of_constant(constant: &crate::ct::CtValue) -> Option<Self>;

    /// The operand as its member's subscript spells it.
    fn subscript(&self) -> String;
}

impl ProjectionKey for String {
    const MEMBER: &'static str = "_get_owned_interior";
    const TYPE: LangItem = LangItem::StringLiteral;

    fn of_constant(constant: &crate::ct::CtValue) -> Option<Self> {
        match constant {
            crate::ct::CtValue::Str(text) => Some(text.clone()),
            _ => None,
        }
    }

    fn subscript(&self) -> String {
        format!("\"{self}\"")
    }
}

impl ProjectionKey for i64 {
    const MEMBER: &'static str = "_get_element";
    const TYPE: LangItem = LangItem::Int;

    fn of_constant(constant: &crate::ct::CtValue) -> Option<Self> {
        match constant {
            crate::ct::CtValue::Int(index) | crate::ct::CtValue::Index(index) => Some(*index),
            crate::ct::CtValue::IntLiteral(literal) => literal.to_i64(),
            _ => None,
        }
    }

    fn subscript(&self) -> String {
        self.to_string()
    }
}

impl<K: ProjectionKey> ProjectionOperand<K> {
    /// The operand a parameter expression is: `Known` once it folds to a
    /// value of the operand's type.
    pub fn of(
        operand: crate::param_expr::ParamExpr,
    ) -> Result<Self, crate::param_expr::ParamError> {
        if let Some(constant) = operand.as_constant() {
            return K::of_constant(constant).map(Self::Known).ok_or_else(|| {
                crate::param_expr::ParamError::TypeMismatch {
                    operation: format!("'{}' operand", K::MEMBER),
                    expected: K::TYPE.name().to_string(),
                    found: constant.to_string(),
                }
            });
        }
        Ok(Self::Expr(operand))
    }

    /// The closed operand, `None` while it is symbolic.
    #[must_use]
    pub const fn known(&self) -> Option<&K> {
        match self {
            Self::Known(value) => Some(value),
            Self::Expr(_) | Self::Binder(_) => None,
        }
    }

    /// This operand after `rewrite` rewrote its expression.
    pub fn try_map(
        &self,
        rewrite: &mut dyn FnMut(
            &crate::param_expr::ParamExpr,
        ) -> Result<
            crate::param_expr::ParamExpr,
            crate::param_expr::ParamError,
        >,
    ) -> Result<Self, crate::param_expr::ParamError> {
        match self {
            Self::Expr(operand) => Self::of(rewrite(operand)?),
            Self::Known(_) | Self::Binder(_) => Ok(self.clone()),
        }
    }

    /// The operand as its member's subscript spells it: a closed operand
    /// as its literal, a symbolic one as its expression.
    #[must_use]
    pub fn subscript(&self) -> String {
        match self {
            Self::Known(value) => value.subscript(),
            other => other.to_string(),
        }
    }
}

impl ElementIndex {
    /// The parameter expression this index is, `None` for a contract's
    /// binder, which only a call decides.
    #[must_use]
    pub fn param_expr(
        &self,
        context: &crate::param_expr::ParamContext,
    ) -> Option<crate::param_expr::ParamExpr> {
        match self {
            Self::Known(index) => Some(context.value_argument(crate::ct::CtValue::Int(*index))),
            Self::Expr(index) => Some(index.clone()),
            Self::Binder(_) => None,
        }
    }
}

impl From<&str> for InteriorTag {
    fn from(tag: &str) -> Self {
        Self::Known(tag.to_owned())
    }
}

impl From<String> for InteriorTag {
    fn from(tag: String) -> Self {
        Self::Known(tag)
    }
}

impl<K: std::fmt::Display> std::fmt::Display for ProjectionOperand<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Known(value) => write!(f, "{value}"),
            Self::Expr(operand) => write!(f, "{operand}"),
            Self::Binder(index) => write!(f, "param#{index}"),
        }
    }
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
/// Stable owner plus its statically known projection path.
pub struct OriginPlace {
    pub root: OwnerId,
    pub path: Vec<OriginSeg>,
}

impl OriginPlace {
    /// The place with its `_subtree` projections removed: the storage
    /// identity a subtree pointer refines rather than changes.
    #[must_use]
    pub fn without_subtree(&self) -> Self {
        Self {
            root: self.root,
            path: self
                .path
                .iter()
                .filter(|segment| !matches!(segment, OriginSeg::Subtree))
                .cloned()
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
/// Canonical checked description of storage a reference may designate.
pub enum Origin {
    Param(OriginParamId),
    /// The receiver's origin in an abstract signature where no `self` place is
    /// bound (a trait method's `origin_of(self)` in an associated-type
    /// application). It is resolved to the concrete receiver origin at the
    /// conformance/call site, and — like every non-`Place` origin — erases from
    /// the runtime ABI.
    SelfParam,
    Place(OriginPlace),
    Union(Vec<Self>),
    Static,
    Untracked {
        mutable: bool,
    },
    /// A struct origin slot the use site infers and this type leaves unbound
    /// (upstream's `_`/`...` placeholder, or an omitted slot where the
    /// annotation position permits omission). Any origin coerces into it; it
    /// coerces into nothing concrete and designates no storage.
    Unbound,
    /// Upstream's `#lit.origin.mutcast<o> : !lit.origin<m>`, the origin
    /// `o.unsafe_mut_cast[m]()` builds and `ImmOrigin(o)` is (at `m =
    /// False`): the same storage as `o`, as an `Origin[mut=m]` value, so a
    /// slot's infer-only `mut` binds `m` and a `Pointer[T, Self.o]` member
    /// names it at `m`. Built only through [`Origin::mut_cast`], so never
    /// nested and never a cast to the mutability its base already has.
    MutCast(Box<Self>, LitOriginMut),
    /// Upstream's `#lit.interior.origin<…>` / `#lit.origin.element<…>` /
    /// `#lit.origin.subtree<…>` over an origin binder or the receiver
    /// (`o._get_owned_interior["tag"]`, `o._get_element[i]`, `o._subtree`):
    /// `base` is `Param` or `SelfParam`, and the path is one or more
    /// `Interior` tags or `Element` indices, then an optional terminal
    /// `Subtree`, or a lone `Subtree`. A place-rooted projection stays in
    /// [`OriginPlace::path`].
    Projected(Box<Self>, Vec<OriginSeg>),
    /// Upstream's `#lit.any.origin` (`ImmUnsafeAnyOrigin`,
    /// `MutUnsafeAnyOrigin`): a distinct origin from the untracked empty
    /// union, which like it names no storage this check tracks.
    UnsafeAny {
        mutable: bool,
    },
    /// Upstream's `origin_of(o)`: the origin of a place whose reference is
    /// at the origin binder `o`, as a signature's `origin_of(x)` over a
    /// `ref[o] x` argument and a call binding a callee's `origin_of(self)`
    /// to such a place name it. It is the storage `o` names, and reduces
    /// to `o` wherever an origin converts ([`Origin::reduced`]), but an
    /// abstract associated application compares it apart from `o`
    /// (`T.IteratorType[origin_of(o)]` is not `T.IteratorType[o]`). Built
    /// only through [`Origin::origin_of`].
    Of(OriginParamId),
    /// Upstream's `#lit.implicit.origin.ref<depth, index>`, printed
    /// `*[depth,index]`: the implicit origin a signature declares for an
    /// argument it takes by address, the `index`-th the signature `depth`
    /// signatures out declares. A declaration types such an argument
    /// `!lit.ref<T, *[0,k]>`, and a `ref` clause naming one names it.
    Implicit {
        depth: u32,
        index: u32,
    },
}

impl Origin {
    /// Upstream's `origin_of` of a place whose reference is at `origin`:
    /// [`Origin::Of`] over an origin binder, and any other origin itself,
    /// as a place, the receiver's origin, and `origin_of(o)` already name
    /// their storage.
    #[must_use]
    pub fn origin_of(origin: Self) -> Self {
        match origin {
            Self::Param(id) => Self::Of(id),
            other => other,
        }
    }

    /// This origin with each [`Origin::Of`] read as the binder it is the
    /// storage of, through unions, casts, and projections: the origin a
    /// conversion, a concrete associated application, and the loan check
    /// compare.
    #[must_use]
    pub fn reduced(&self) -> Self {
        if !self.mentions_origin_of() {
            return self.clone();
        }
        match self {
            Self::Of(id) => Self::Param(*id),
            Self::Union(members) => Self::union(members.iter().map(Self::reduced)),
            Self::MutCast(inner, mutability) => Self::mut_cast(inner.reduced(), mutability.clone()),
            Self::Projected(base, path) => Self::Projected(Box::new(base.reduced()), path.clone()),
            other => other.clone(),
        }
    }

    /// Whether an [`Origin::Of`] occurs in this origin, through unions,
    /// casts, and projections.
    #[must_use]
    pub fn mentions_origin_of(&self) -> bool {
        match self {
            Self::Of(_) => true,
            Self::Union(members) => members.iter().any(Self::mentions_origin_of),
            Self::MutCast(inner, _) | Self::Projected(inner, _) => inner.mentions_origin_of(),
            _ => false,
        }
    }

    /// The origin a raw `!lit.origin` attribute names, and its mutability:
    /// `shape` is the attribute's whitespace-free spelling, its one `{}`
    /// hole the `i1` mutability `operand` holds. Upstream's named origins
    /// are these attributes: `#lit.any.origin` (`AnyOrigin`,
    /// `UnsafeAnyOrigin`), the empty `#lit.origin.union<>`
    /// (`UntrackedOrigin`), and the static constants' field of
    /// `#lit.static.origin` (`ImmStaticOrigin`). `None` for any other
    /// attribute.
    #[must_use]
    pub fn from_lit_attribute(shape: &str, operand: Option<bool>) -> Option<(Self, bool)> {
        let (head, mutable) = match operand {
            Some(mutable) => (shape.strip_suffix(":!lit.origin<{}>")?, mutable),
            None => shape
                .strip_suffix(":!lit.origin<true>")
                .map(|head| (head, true))
                .or_else(|| {
                    shape
                        .strip_suffix(":!lit.origin<false>")
                        .map(|head| (head, false))
                })?,
        };
        let origin = match head {
            "#lit.any.origin" => Self::UnsafeAny { mutable },
            "#lit.origin.union<>" => Self::Untracked { mutable },
            head if !mutable
                && head
                    == STATIC_CONSTANTS_ORIGIN
                        .split_whitespace()
                        .collect::<String>() =>
            {
                Self::Static
            }
            _ => return None,
        };
        Some((origin, mutable))
    }

    /// The raw `!lit.origin` attribute this origin is at mutability
    /// `mutable`, as [`Origin::from_lit_attribute`] reads it: `None` for an
    /// origin no named origin is.
    #[must_use]
    pub fn lit_attribute(&self, mutable: bool) -> Option<String> {
        let head = match self {
            Self::UnsafeAny { .. } => "#lit.any.origin",
            Self::Untracked { .. } => "#lit.origin.union<>",
            Self::Static => {
                return Some(format!("{STATIC_CONSTANTS_ORIGIN} : !lit.origin<false>"));
            }
            _ => return None,
        };
        Some(format!("{head} : !lit.origin<{mutable}>"))
    }

    /// Upstream's `_get_owned_interior[tag]`: the interior-generation
    /// projection `tag` below this origin, through unions and an
    /// `ImmOrigin(...)` cast. `None` for an origin naming no tracked storage
    /// (static, untracked, unsafe-any, unbound) and below a `_subtree`.
    #[must_use]
    pub fn owned_interior(&self, tag: impl Into<InteriorTag>) -> Option<Self> {
        self.project(&OriginSeg::Interior(tag.into()))
    }

    /// Upstream's `_get_element[index]`: the element projection `index`
    /// below this origin, under the same rules as
    /// [`Origin::owned_interior`].
    #[must_use]
    pub fn element(&self, index: ElementIndex) -> Option<Self> {
        self.project(&OriginSeg::Element(index))
    }

    /// Upstream's `_subtree`: the conservative subtree projection of this
    /// origin, under the same rules as [`Origin::owned_interior`].
    #[must_use]
    pub fn subtree(&self) -> Option<Self> {
        self.project(&OriginSeg::Subtree)
    }

    /// Whether this origin names no storage the check tracks: the untracked
    /// empty union or the unsafe-any origin.
    #[must_use]
    pub const fn is_untracked(&self) -> bool {
        matches!(self, Self::Untracked { .. } | Self::UnsafeAny { .. })
    }

    /// The origin binder or receiver a projected origin is rooted in, or the
    /// origin itself.
    #[must_use]
    pub fn projection_base(&self) -> &Self {
        match self {
            Self::Projected(base, _) => base,
            other => other,
        }
    }

    /// The `ImmOrigin(origin)` cast of `origin`, upstream's
    /// `origin.unsafe_mut_cast[False]()` ([`Origin::mut_cast`]).
    #[must_use]
    pub fn immutable(origin: Self) -> Self {
        Self::mut_cast(origin, LitOriginMut::Known(false))
    }

    /// The `origin` and `mut` arguments of a pointer into static storage
    /// at `mutable`: upstream's `StaticConstantOrigin`, and at `mutable`
    /// its `unsafe_mut_cast[True]()`.
    #[must_use]
    pub fn static_at(mutable: bool) -> (Self, Mutability) {
        (
            Self::mut_cast(Self::Static, LitOriginMut::Known(mutable)),
            Mutability::of(mutable),
        )
    }

    /// Upstream's `origin.unsafe_mut_cast[mutability]()`, the
    /// `#lit.origin.mutcast` attribute, canonical as the pin compares it: a
    /// cast of a cast is the outer cast of the base, a known cast to the
    /// mutability the origin already has is the origin itself, an untracked
    /// or unsafe-any origin takes the flag, and an unbound slot stays
    /// unbound.
    #[must_use]
    pub fn mut_cast(origin: Self, mutability: LitOriginMut) -> Self {
        let origin = match origin {
            Self::MutCast(base, _) => *base,
            other => other,
        };
        match (origin, mutability) {
            (Self::Unbound, _) => Self::Unbound,
            (Self::Untracked { .. }, LitOriginMut::Known(mutable)) => Self::Untracked { mutable },
            (Self::UnsafeAny { .. }, LitOriginMut::Known(mutable)) => Self::UnsafeAny { mutable },
            (origin, LitOriginMut::Known(mutable))
                if origin.static_mutability() == Some(mutable) =>
            {
                origin
            }
            (origin, mutability) => Self::MutCast(Box::new(origin), mutability),
        }
    }

    /// The `mut` an `Origin[mut=...]` binder bound to this origin takes when
    /// the origin alone decides it: a known cast's, `false` for the static
    /// origin, and an untracked or unsafe-any origin's flag. `None` where
    /// the storage it names (or a binder) decides it.
    pub const fn static_mutability(&self) -> Option<bool> {
        match self {
            Self::MutCast(_, LitOriginMut::Known(mutable))
            | Self::Untracked { mutable }
            | Self::UnsafeAny { mutable } => Some(*mutable),
            Self::Static => Some(false),
            _ => None,
        }
    }

    /// The symbolic mutability a cast to a binder's `Bool` holds
    /// (`o.unsafe_mut_cast[m]()`); `None` for any other origin.
    #[must_use]
    pub const fn symbolic_cast_mutability(&self) -> Option<&crate::param_expr::ParamExpr> {
        match self {
            Self::MutCast(_, LitOriginMut::Expr(mutability)) => Some(mutability),
            _ => None,
        }
    }

    /// Whether a symbolic parameter expression within this origin, through
    /// unions and projections, satisfies `predicate`: a cast's mutability
    /// (`o.unsafe_mut_cast[m]()`), an interior projection's tag
    /// (`o._get_owned_interior[name]`), or an element projection's index
    /// (`o._get_element[i]`).
    pub fn any_symbolic_expr(
        &self,
        predicate: &mut dyn FnMut(&crate::param_expr::ParamExpr) -> bool,
    ) -> bool {
        let mut path_reads = |path: &[OriginSeg]| {
            path.iter().any(|segment| match segment {
                OriginSeg::Interior(InteriorTag::Expr(read))
                | OriginSeg::Element(ElementIndex::Expr(read)) => predicate(read),
                _ => false,
            })
        };
        match self {
            Self::MutCast(base, mutability) => {
                matches!(mutability, LitOriginMut::Expr(read) if predicate(read))
                    || base.any_symbolic_expr(predicate)
            }
            Self::Union(members) => members
                .iter()
                .any(|member| member.any_symbolic_expr(predicate)),
            Self::Projected(base, path) => path_reads(path) || base.any_symbolic_expr(predicate),
            Self::Place(place) => path_reads(&place.path),
            _ => false,
        }
    }

    /// This origin with each symbolic parameter expression
    /// ([`Origin::any_symbolic_expr`]) rewritten by `rewrite`, through
    /// unions and projections: a cast whose mutability folds is canonical
    /// again ([`Origin::mut_cast`]), and a tag that folds is closed.
    pub fn try_map_symbolic_exprs(
        &self,
        rewrite: &mut dyn FnMut(
            &crate::param_expr::ParamExpr,
        ) -> Result<
            crate::param_expr::ParamExpr,
            crate::param_expr::ParamError,
        >,
    ) -> Result<Self, crate::param_expr::ParamError> {
        if !self.any_symbolic_expr(&mut |_| true) {
            return Ok(self.clone());
        }
        let mut path = |path: &[OriginSeg]| try_map_path_exprs(path, &mut *rewrite);
        Ok(match self {
            Self::MutCast(base, mutability) => Self::mut_cast(
                base.try_map_symbolic_exprs(rewrite)?,
                mutability.try_map(&mut *rewrite)?,
            ),
            Self::Union(members) => Self::union(
                members
                    .iter()
                    .map(|member| member.try_map_symbolic_exprs(rewrite))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            Self::Projected(base, segments) => {
                let segments = path(segments)?;
                Self::Projected(Box::new(base.try_map_symbolic_exprs(rewrite)?), segments)
            }
            Self::Place(place) => Self::Place(OriginPlace {
                root: place.root,
                path: path(&place.path)?,
            }),
            other => other.clone(),
        })
    }

    /// This origin, of a signature's argument, in the same signature behind
    /// `leading` more implicit origins: each implicit origin of the
    /// signature it names is `leading` later.
    #[must_use]
    pub fn behind_implicit(&self, leading: u32) -> Self {
        self.map_implicit(&|index| index + leading)
    }

    /// This origin with each implicit origin of its own signature it names,
    /// `*[0,k]`, the one `index` gives for `k`.
    #[must_use]
    pub fn map_implicit(&self, index: &dyn Fn(u32) -> u32) -> Self {
        match self {
            Self::Implicit {
                depth: 0,
                index: at,
            } => Self::Implicit {
                depth: 0,
                index: index(*at),
            },
            Self::Union(members) => Self::Union(
                members
                    .iter()
                    .map(|member| member.map_implicit(index))
                    .collect(),
            ),
            Self::Projected(base, path) => {
                Self::Projected(Box::new(base.map_implicit(index)), path.clone())
            }
            Self::MutCast(base, mutability) => {
                Self::MutCast(Box::new(base.map_implicit(index)), mutability.clone())
            }
            other => other.clone(),
        }
    }

    /// This origin with each implicit origin of its own signature it names,
    /// `*[0,k]`, replaced by the operand's `value` gives for `k`, as
    /// upstream's `substituteImplicitOriginsIntoValues` replaces it in a
    /// callee's signature. One `value` leaves open keeps naming its argument,
    /// and an implicit origin of an enclosing signature is not this one's.
    #[must_use]
    pub fn substitute_implicit(&self, value: &dyn Fn(u32) -> Option<Self>) -> Self {
        match self {
            Self::Implicit { depth: 0, index } => value(*index).unwrap_or_else(|| self.clone()),
            Self::Union(members) => Self::union(
                members
                    .iter()
                    .map(|member| member.substitute_implicit(value)),
            ),
            Self::Projected(base, path) => base.substitute_implicit(value).reprojected(path),
            Self::MutCast(base, mutability) => {
                Self::mut_cast(base.substitute_implicit(value), mutability.clone())
            }
            other => other.clone(),
        }
    }

    /// Whether this origin projects an interior at a tag only an
    /// instantiation decides, through unions and casts: upstream's
    /// `#lit.interior.origin<o, name.value>`, which it rejects where a call
    /// result names it.
    #[must_use]
    pub fn has_parametric_interior(&self) -> bool {
        let parametric = |path: &[OriginSeg]| {
            path.iter()
                .any(|segment| matches!(segment, OriginSeg::Interior(tag) if tag.known().is_none()))
        };
        match self {
            Self::Place(place) => parametric(&place.path),
            Self::Projected(base, path) => parametric(path) || base.has_parametric_interior(),
            Self::MutCast(base, _) => base.has_parametric_interior(),
            Self::Union(members) => members.iter().any(Self::has_parametric_interior),
            _ => false,
        }
    }

    /// The storage this origin designates, below a mutability cast.
    #[must_use]
    pub fn uncast(&self) -> &Self {
        match self {
            Self::MutCast(inner, _) => inner,
            other => other,
        }
    }

    /// Whether this is an `ImmOrigin(...)` cast, one to `False`.
    #[must_use]
    pub const fn is_immutable_cast(&self) -> bool {
        matches!(self, Self::MutCast(_, LitOriginMut::Known(false)))
    }

    /// Whether this origin is `root` or a field or element projection of it
    /// at any depth, upstream's `isSpecializedOriginWithin`: the walk
    /// toward the base steps only through `Field` and `Element` segments,
    /// so an interior, a subtree, or a dynamic index (`AnyIndex`) on
    /// either side is within only itself. Unions and mutability casts are
    /// the callers' to pair.
    #[must_use]
    pub fn is_specialized_within(&self, root: &Self) -> bool {
        if self == root {
            return true;
        }
        let opaque = |origin: &Self| {
            let last = match origin {
                Self::Place(place) => place.path.last(),
                Self::Projected(_, path) => path.last(),
                Self::UnsafeAny { .. } => return true,
                _ => return false,
            };
            matches!(
                last,
                Some(OriginSeg::Interior(_) | OriginSeg::Subtree | OriginSeg::AnyIndex)
            )
        };
        if opaque(self) || opaque(root) {
            return false;
        }
        let mut current = self.clone();
        while let Some(base) = current.specialized_base() {
            if base == *root {
                return true;
            }
            current = base;
        }
        false
    }

    /// Whether a struct origin argument `self` satisfies the slot `expected`
    /// when a struct type coerces into another: an unbound slot accepts any
    /// origin, a struct binder or a concrete place accepts itself and its
    /// field and element projections ([`Self::is_specialized_within`]), a
    /// `_subtree` slot also accepts the storage it projects, and an
    /// untracked or union slot accepts what lies within it.
    pub fn coerces_to(&self, expected: &Self) -> bool {
        if matches!(expected, Self::Unbound) || self.is_specialized_within(expected) {
            return true;
        }
        if self.mentions_origin_of() || expected.mentions_origin_of() {
            return self.reduced().coerces_to(&expected.reduced());
        }
        // A mutability cast is a distinct origin value: it agrees only with
        // a cast to the same mutability over agreeing storage. The checker
        // folds a cast to the mutability its storage already has before
        // comparing.
        match (self, expected) {
            (Self::MutCast(actual, own), Self::MutCast(slot, mutability)) => {
                return own == mutability && actual.coerces_to(slot);
            }
            (_, Self::MutCast(..)) => return false,
            _ => {}
        }
        match expected {
            // A `_subtree` slot accepts the storage it projects, as upstream
            // converts `S[o]` to `S[o._subtree]`; a subtree origin fits
            // only its own slot.
            Self::Place(_) | Self::Projected(..) => {
                let actual = self.without_subtree();
                actual == *self && actual == expected.without_subtree()
            }
            Self::Unbound
            | Self::Param(_)
            | Self::Of(_)
            | Self::SelfParam
            | Self::Implicit { .. }
            | Self::Static
            | Self::MutCast(..) => false,
            Self::Untracked { .. } | Self::UnsafeAny { .. } => !matches!(self, Self::Unbound),
            Self::Union(members) => match self {
                Self::Unbound => false,
                Self::Union(actual) => actual.iter().all(|member| member.coerces_to(expected)),
                _ => members.iter().any(|member| self.coerces_to(member)),
            },
        }
    }

    /// The origin with each origin parameter `origins` binds replaced by its
    /// argument, through unions.
    #[must_use]
    pub fn substitute_params<S: std::hash::BuildHasher>(
        &self,
        origins: &std::collections::HashMap<u32, Self, S>,
    ) -> Self {
        match self {
            Self::Param(id) => origins.get(&id.0).cloned().unwrap_or_else(|| self.clone()),
            Self::Of(id) => origins
                .get(&id.0)
                .cloned()
                .map_or_else(|| self.clone(), Self::origin_of),
            Self::Union(members) => Self::Union(
                members
                    .iter()
                    .map(|member| member.substitute_params(origins))
                    .collect(),
            ),
            Self::MutCast(inner, mutability) => {
                Self::mut_cast(inner.substitute_params(origins), mutability.clone())
            }
            Self::Projected(base, path) => base.substitute_params(origins).reprojected(path),
            _ => self.clone(),
        }
    }

    /// The origin with each trailing `_subtree` projection removed: the
    /// storage identity a subtree projection refines rather than changes.
    #[must_use]
    pub fn without_subtree(&self) -> Self {
        match self {
            Self::Place(place) => Self::Place(place.without_subtree()),
            Self::Projected(base, path) => match path.as_slice() {
                [OriginSeg::Subtree] => (**base).clone(),
                [prefix @ .., OriginSeg::Subtree] => Self::Projected(base.clone(), prefix.to_vec()),
                _ => self.clone(),
            },
            other => other.clone(),
        }
    }

    /// The origin with each of `path`'s interior and subtree segments
    /// projected in turn ([`Origin::owned_interior`], [`Origin::subtree`]).
    #[must_use]
    pub fn project_path(&self, path: &[OriginSeg]) -> Option<Self> {
        path.iter()
            .try_fold(self.clone(), |origin, segment| origin.project(segment))
    }

    /// A projection's base substituted to `self`, with the projection's
    /// `path` re-applied: an origin naming no tracked storage has no region
    /// to project, so it stands whole, as an explicit
    /// `MutUntrackedOrigin._get_owned_interior[...]` argument does.
    #[must_use]
    pub fn reprojected(self, path: &[OriginSeg]) -> Self {
        self.project_path(path).unwrap_or(self)
    }
}

impl Origin {
    /// The loan-tracked origin a pointer under this origin argument keeps:
    /// the storage below a mutability cast, with a binder's or the
    /// receiver's projection dropped. `None` for the static, untracked, and
    /// unsafe-any origins, which hold no loan, and for an unbound slot.
    #[must_use]
    pub fn pointer_loan_origin(&self) -> Option<Self> {
        match self.uncast() {
            Self::Place(_)
            | Self::Union(_)
            | Self::Param(_)
            | Self::SelfParam
            | Self::Implicit { .. } => Some(self.uncast().clone()),
            Self::Of(id) => Some(Self::Param(*id)),
            Self::Projected(base, _) => matches!(
                **base,
                Self::Param(_) | Self::SelfParam | Self::Implicit { .. }
            )
            .then(|| (**base).clone()),
            Self::Static
            | Self::Untracked { .. }
            | Self::UnsafeAny { .. }
            | Self::Unbound
            | Self::MutCast(..) => None,
        }
    }

    /// The `origin` and `mut` arguments a `Pointer` holding this origin at
    /// `mutability` is canonically spelled with: a known mutability cast
    /// over storage other than the static origin is that storage at the
    /// cast's mutability, and a symbolic cast is its storage at
    /// `mutability`. `None` for an origin no pointer holds (an unbound
    /// slot, a projection other than interior tags, element indices, and a
    /// trailing `._subtree` below a binder or the receiver, a union with a
    /// binder or receiver member) and for a mutability its origin
    /// contradicts: the static origin under any but immutable, an
    /// untracked or unsafe-any origin under any but its own. A place holds
    /// any mutability: below a `ref` parameter it is the parameter's
    /// binder's (`origin_of(x.a)` in `def g[m: Bool, //, o:
    /// Origin[mut=m]](ref[o] x: S)` is at `m`).
    #[must_use]
    pub fn canonical_pointer_parts(&self, mutability: &Mutability) -> Option<(Self, Mutability)> {
        let held = || (self.clone(), mutability.clone());
        match self {
            Self::MutCast(inner, LitOriginMut::Known(mutable)) if **inner == Self::Static => {
                Some((
                    Self::mut_cast(Self::Static, LitOriginMut::Known(*mutable)),
                    Mutability::of(*mutable),
                ))
            }
            Self::MutCast(inner, LitOriginMut::Known(mutable)) => {
                inner.canonical_pointer_parts(&Mutability::of(*mutable))
            }
            Self::MutCast(inner, LitOriginMut::Expr(_)) => {
                inner.canonical_pointer_parts(mutability)
            }
            Self::Union(members) => members.iter().all(concrete_union_member).then(held),
            Self::Place(_) | Self::Param(_) | Self::SelfParam | Self::Implicit { .. } => {
                Some(held())
            }
            Self::Of(id) => Some((Self::Param(*id), mutability.clone())),
            Self::Projected(base, path) => {
                let projection = path
                    .strip_suffix(&[OriginSeg::Subtree])
                    .unwrap_or(path)
                    .iter()
                    .all(|segment| {
                        matches!(segment, OriginSeg::Interior(_) | OriginSeg::Element(_))
                    });
                (projection
                    && !path.is_empty()
                    && matches!(
                        **base,
                        Self::Param(_) | Self::SelfParam | Self::Implicit { .. }
                    ))
                .then(held)
            }
            Self::Static => (*mutability == Mutability::Immutable).then(held),
            Self::Untracked { mutable } | Self::UnsafeAny { mutable } => {
                (mutability.known() == Some(*mutable)).then(held)
            }
            Self::Unbound => None,
        }
    }

    /// The origin a clone origin binder `binder` stands for when a pointer
    /// under this canonical origin names a caller place
    /// ([`Origin::canonical_pointer_parts`]): the binder, re-projected by
    /// the place's interior-generation tags and terminal `._subtree` below
    /// the place it binds, a place reached through fields. `None` for any
    /// other origin, and for a place with a field below an interior
    /// segment, which no clone binder stands for.
    #[must_use]
    pub fn clone_binder_for_place(&self, binder: OriginParamId) -> Option<Self> {
        let Self::Place(place) = self else {
            return None;
        };
        let base = place
            .path
            .iter()
            .take_while(|segment| {
                matches!(
                    segment,
                    OriginSeg::Field(_) | OriginSeg::AnyIndex | OriginSeg::Element(_)
                )
            })
            .count();
        let tail = &place.path[base..];
        tail.strip_suffix(&[OriginSeg::Subtree])
            .unwrap_or(tail)
            .iter()
            .all(|segment| matches!(segment, OriginSeg::Interior(_)))
            .then(|| Self::Param(binder).reprojected(tail))
    }

    /// Whether a `Pointer` can hold this origin at `mutability`
    /// ([`Origin::canonical_pointer_parts`]).
    #[must_use]
    pub fn holdable_by_pointer(&self, mutability: &Mutability) -> bool {
        self.canonical_pointer_parts(mutability).is_some()
    }

    /// The origin binder a pointer origin is rooted in, below a mutability
    /// cast, with the interior and subtree projection below it: `o` and
    /// `o._get_owned_interior["tag"]._subtree` both name `o`. `None` for
    /// an origin no binder roots.
    #[must_use]
    pub fn binder_projection(&self) -> Option<(OriginParamId, &[OriginSeg])> {
        match self.uncast() {
            Self::Param(id) => Some((*id, &[])),
            Self::Projected(base, path) => match **base {
                Self::Param(id) => Some((id, path.as_slice())),
                _ => None,
            },
            _ => None,
        }
    }

    /// The origin a binder pointer projected by `tail` binds its binder to
    /// when it matches this pointer origin: the origin with that trailing
    /// projection removed, or `None` when it does not end in it. A place
    /// drops the tail from its path and a projected origin binder from its
    /// projection; any other origin matches only an empty tail.
    #[must_use]
    pub fn without_projection(&self, tail: &[OriginSeg]) -> Option<Self> {
        let kept = |path: &[OriginSeg]| {
            path.ends_with(tail)
                .then(|| path[..path.len() - tail.len()].to_vec())
        };
        match self {
            Self::Place(place) => kept(&place.path).map(|path| {
                Self::Place(OriginPlace {
                    root: place.root,
                    path,
                })
            }),
            Self::Projected(base, path) if matches!(**base, Self::Param(_)) => {
                kept(path).map(|path| {
                    if path.is_empty() {
                        (**base).clone()
                    } else {
                        Self::Projected(base.clone(), path)
                    }
                })
            }
            other => tail.is_empty().then(|| other.clone()),
        }
    }

    /// The places this origin names below a mutability cast: the place
    /// itself, or each place member of a union, in the union's normalized
    /// order.
    pub fn places(&self) -> impl Iterator<Item = &OriginPlace> {
        let members = match self.uncast() {
            Self::Union(members) => members.as_slice(),
            single => std::slice::from_ref(single),
        };
        members.iter().filter_map(|member| match member.uncast() {
            Self::Place(place) => Some(place),
            _ => None,
        })
    }

    /// Whether every origin this one names below its mutability casts is a
    /// place, or storage no caller tracks: none is an origin binder's, the
    /// receiver's, or unbound.
    #[must_use]
    pub fn names_no_binder(&self) -> bool {
        match self.uncast() {
            Self::Place(_) | Self::Static | Self::Untracked { .. } | Self::UnsafeAny { .. } => true,
            Self::Union(members) => {
                !members.is_empty() && members.iter().all(Self::names_no_binder)
            }
            _ => false,
        }
    }

    /// Whether a pointer under this origin argument statically designates
    /// one checked place: a place, or the receiver's `origin_of(self)`, not
    /// projected into a multi-element domain. Such a pointer is a
    /// frame/slot handle, so indexing it is the offset-0 dereference and
    /// address arithmetic over it is rejected (R2212). A callable's own
    /// origin binder is not one: a call may bind it to heap storage, as a
    /// static, untracked, or unsafe-any origin may be.
    #[must_use]
    pub fn single_place(&self) -> bool {
        matches!(
            self.uncast().projection_base(),
            Self::Place(_) | Self::SelfParam
        ) && !self.multi_element()
    }

    /// Whether a pointer under this origin argument designates a
    /// multi-element domain, making non-zero offset dereferences legal: a
    /// place, origin binder, or receiver origin projected into an
    /// interior-generation segment (collection-owned element storage).
    #[must_use]
    pub fn multi_element(&self) -> bool {
        matches!(self.projection_path().last(), Some(OriginSeg::Interior(_)))
    }

    /// Whether this origin ends in the conservative `._subtree` projection.
    /// A subtree pointer designates its root or any descendant, so nothing
    /// may re-derive an exact place from its origin: dereferences go
    /// through the runtime handle, and its generation stales on any
    /// mutation at or below the root.
    #[must_use]
    pub fn ends_in_subtree(&self) -> bool {
        matches!(self.projection_path().last(), Some(OriginSeg::Subtree))
    }

    /// The projection below this origin's place, binder, or receiver,
    /// beneath a mutability cast.
    fn projection_path(&self) -> &[OriginSeg] {
        match self.uncast() {
            Self::Place(place) => &place.path,
            Self::Projected(_, path) => path,
            _ => &[],
        }
    }

    /// The origin one field or element projection above this one,
    /// upstream's `OriginType::getProjectionBase`, or `None` when this
    /// origin is not such a projection.
    fn specialized_base(&self) -> Option<Self> {
        match self {
            Self::Place(place) => match place.path.split_last() {
                Some((OriginSeg::Field(_) | OriginSeg::Element(_), rest)) => {
                    Some(Self::Place(OriginPlace {
                        root: place.root,
                        path: rest.to_vec(),
                    }))
                }
                _ => None,
            },
            Self::Projected(base, path) => match path.split_last() {
                Some((OriginSeg::Field(_) | OriginSeg::Element(_), [])) => Some((**base).clone()),
                Some((OriginSeg::Field(_) | OriginSeg::Element(_), rest)) => {
                    Some(Self::Projected(base.clone(), rest.to_vec()))
                }
                _ => None,
            },
            _ => None,
        }
    }
}

impl std::fmt::Display for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Param(id) => write!(f, "origin#{}", id.0),
            Self::Of(id) => write!(f, "origin_of(origin#{})", id.0),
            Self::SelfParam => write!(f, "origin_of(self)"),
            Self::Implicit { depth, index } => write!(f, "*[{depth},{index}]"),
            Self::Unbound => write!(f, "_"),
            Self::Place(place) => {
                write!(f, "origin_of(#{}", place.root.0)?;
                for segment in &place.path {
                    match segment {
                        OriginSeg::Field(name) => write!(f, ".{name}")?,
                        OriginSeg::AnyIndex => write!(f, "[_]")?,
                        OriginSeg::Interior(tag) => write!(f, ".<{tag}>")?,
                        OriginSeg::Element(index) => write!(f, ".[{index}]")?,
                        OriginSeg::Subtree => write!(f, "~")?,
                    }
                }
                write!(f, ")")
            }
            Self::Union(origins) => {
                for (index, origin) in origins.iter().enumerate() {
                    if index > 0 {
                        write!(f, " | ")?;
                    }
                    write!(f, "{origin}")?;
                }
                Ok(())
            }
            Self::Static => write!(f, "{}", LangItem::ImmStaticOrigin.name()),
            Self::MutCast(inner, LitOriginMut::Known(false)) => {
                write!(f, "{}({inner})", LangItem::ImmOrigin.name())
            }
            Self::MutCast(inner, LitOriginMut::Known(mutable)) => {
                write!(
                    f,
                    "{inner}.unsafe_mut_cast[{}]()",
                    if *mutable { "True" } else { "False" }
                )
            }
            Self::MutCast(inner, LitOriginMut::Expr(mutability)) => {
                write!(f, "{inner}.unsafe_mut_cast[{mutability}]()")
            }
            Self::Projected(base, path) => {
                write!(f, "{base}")?;
                for segment in path {
                    match segment {
                        OriginSeg::Interior(tag) => {
                            write!(f, "._get_owned_interior[{}]", tag.subscript())?;
                        }
                        OriginSeg::Element(index) => {
                            write!(f, "._get_element[{}]", index.subscript())?;
                        }
                        OriginSeg::Subtree => write!(f, "._subtree")?,
                        OriginSeg::Field(name) => write!(f, ".{name}")?,
                        OriginSeg::AnyIndex => write!(f, "[_]")?,
                    }
                }
                Ok(())
            }
            Self::UnsafeAny { mutable } => {
                write!(f, "{}UnsafeAnyOrigin", if *mutable { "Mut" } else { "Imm" })
            }
            Self::Untracked { mutable } => {
                write!(f, "{}UntrackedOrigin", if *mutable { "Mut" } else { "Imm" })
            }
        }
    }
}

/// Access performed through one captured origin when a callable is invoked.
///
/// This is deliberately part of the static environment summary: an `OriginSet`
/// by itself extends lifetimes but cannot tell persistent-loan analysis whether
/// an indirect call reads or may mutate captured storage.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum CaptureAccess {
    Read,
    Write,
}

/// One canonical concrete dependency in a capturing callable environment.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct CaptureOrigin {
    pub origin: Origin,
    pub access: CaptureAccess,
}

impl CaptureOrigin {
    pub const fn read(origin: Origin) -> Self {
        Self {
            origin,
            access: CaptureAccess::Read,
        }
    }

    pub const fn write(origin: Origin) -> Self {
        Self {
            origin,
            access: CaptureAccess::Write,
        }
    }
}

/// The origin dependencies of a capturing callable.
///
/// Mojo's `OriginSet` is deliberately separate from an [`Origin`] union: it is
/// the canonical set of owner origins retained by a callable environment, not
/// an origin a reference value can designate.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct CaptureOriginSet(pub Vec<CaptureOrigin>);

impl CaptureOriginSet {
    /// Construct a concrete set with nested unions flattened, duplicates
    /// removed, and members in the same canonical order used by [`Origin`]. If
    /// the same exact origin is both read and written, the write summary
    /// subsumes the read.
    pub fn concrete(captures: impl IntoIterator<Item = CaptureOrigin>) -> Self {
        let mut members = Vec::new();
        for capture in captures {
            match capture.origin {
                Origin::Union(origins) => {
                    members.extend(origins.into_iter().map(|origin| CaptureOrigin {
                        origin,
                        access: capture.access,
                    }));
                }
                origin => members.push(CaptureOrigin {
                    origin,
                    access: capture.access,
                }),
            }
        }
        members.sort_by(|left, right| {
            cmp_origin(&left.origin, &right.origin).then(left.access.cmp(&right.access))
        });
        let mut canonical: Vec<CaptureOrigin> = Vec::with_capacity(members.len());
        for member in members {
            if let Some(previous) = canonical.last_mut()
                && previous.origin == member.origin
            {
                previous.access = previous.access.max(member.access);
            } else {
                canonical.push(member);
            }
        }
        Self(canonical)
    }

    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}

/// How a checked callable relates to an environment.
///
/// `Default` is the unqualified `def(...)` callable constraint. It is not an
/// implicit wildcard coercion: later bound solving may explicitly accept a
/// concrete environment for such a constraint, but ordinary value coercion
/// compares this fact exactly. `Thin` is an explicitly non-capturing function;
/// `Capturing` retains its `OriginSet` contract.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
pub enum CallableEnvironment {
    #[default]
    Default,
    Thin,
    Capturing(CaptureOriginSet),
}

impl CallableEnvironment {
    /// The capture set the environment retains when invoked.
    pub const fn captures(&self) -> Option<&CaptureOriginSet> {
        match self {
            Self::Capturing(captures) => Some(captures),
            Self::Default | Self::Thin => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
/// Permission available through a checked reference.
///
/// It is a closed `Bool`, or the `Bool` binder that decides it, as
/// upstream's `!lit.origin<m>` holds the `#kgen.param.decl.ref<"m">` a
/// binder `o: Origin[mut=m]` declares.
pub enum Mutability {
    Immutable,
    Mutable,
    Param(Box<crate::param_expr::ParamRef>),
    /// A `Bool` expression over more than one binder: the `and` of a union's
    /// members' ([`Mutability::and`]).
    Expr(Box<crate::param_expr::ParamExpr>),
}

impl Mutability {
    /// The symbolic mutability the `Bool` binder `binder` decides.
    #[must_use]
    pub fn param(binder: crate::param_expr::ParamRef) -> Self {
        Self::Param(Box::new(binder))
    }

    /// The closed mutability `mutable` says.
    #[must_use]
    pub const fn of(mutable: bool) -> Self {
        if mutable {
            Self::Mutable
        } else {
            Self::Immutable
        }
    }

    /// The mutability a call's argument decides, `!lit.origin<?>`.
    #[must_use]
    pub fn unsolved() -> Self {
        Self::Expr(Box::new(
            crate::param_expr::ParamContext::shared().unsolved(crate::param_expr::MetaTy::bool()),
        ))
    }

    /// Whether a call's argument decides it ([`Self::unsolved`]).
    #[must_use]
    pub fn is_unsolved(&self) -> bool {
        matches!(self, Self::Expr(_)) && *self == Self::unsolved()
    }

    /// Whether this mutability permits writes, when that is statically
    /// known: `None` for a binder's symbolic `mut`.
    #[must_use]
    pub const fn known(&self) -> Option<bool> {
        match self {
            Self::Mutable => Some(true),
            Self::Immutable => Some(false),
            Self::Param(_) | Self::Expr(_) => None,
        }
    }

    /// The mutability of a union of an origin as mutable as this one and one
    /// as mutable as `other`: the `and` of the two, as upstream's
    /// `OriginUnionAttr::get` computes it. `None` when either is no `Bool`.
    #[must_use]
    pub fn and(&self, other: &Self) -> Option<Self> {
        if self == other {
            return Some(self.clone());
        }
        crate::param_expr::ParamContext::shared()
            .op(
                crate::param_expr::ParamOp::BoolAnd,
                &[self.mut_argument(), other.mut_argument()],
            )
            .ok()
            .and_then(|both| Self::of_bool(&both))
    }

    /// This mutability as a `Pointer`'s `mut` argument: a `Bool`, or the
    /// read of the binder that decides it (upstream's `o: Origin[mut=m]`
    /// ties a pointer's `mut` to `m`).
    #[must_use]
    pub fn mut_argument(&self) -> crate::param_expr::ParamExpr {
        let context = crate::param_expr::ParamContext::shared();
        match self {
            Self::Mutable => context.value_argument(crate::ct::CtValue::Bool(true)),
            Self::Immutable => context.value_argument(crate::ct::CtValue::Bool(false)),
            Self::Param(binder) => binder.mutability_read(),
            Self::Expr(expression) => (**expression).clone(),
        }
    }

    /// The mutability a `Pointer`'s `mut` argument says ([`Self::of_bool`]):
    /// a closed `Bool`, or the read of the binder that decides it. `None`
    /// for any other expression.
    #[must_use]
    pub fn of_mut_argument(argument: &crate::param_expr::ParamExpr) -> Option<Self> {
        Self::of_bool(argument).filter(|mutability| !matches!(mutability, Self::Expr(_)))
    }

    /// The mutability a `Bool` expression decides
    /// ([`Mutability::mut_argument`]), a raw `x_is_mut`'s storage read as
    /// the `Bool` it creates. `None` for an expression that is no `Bool`.
    #[must_use]
    pub fn of_bool(argument: &crate::param_expr::ParamExpr) -> Option<Self> {
        let argument = &crate::param_expr::ParamContext::shared()
            .bool_at(argument, &crate::param_expr::MetaTy::bool())
            .ok()?;
        match argument.as_constant() {
            Some(crate::ct::CtValue::Bool(mutable)) => Some(Self::of(*mutable)),
            Some(_) => None,
            None => Some(argument.as_decl_ref().map_or_else(
                || Self::Expr(Box::new(argument.clone())),
                |binder| Self::param(binder.clone()),
            )),
        }
    }

    /// This mutability with its binders' reads replaced through `replace`,
    /// as a substitution binds any `mut=` argument: unchanged when closed,
    /// or when `replace` yields no `Bool`.
    #[must_use]
    pub fn replaced(
        &self,
        replace: impl FnOnce(&crate::param_expr::ParamExpr) -> Option<crate::param_expr::ParamExpr>,
    ) -> Self {
        match self {
            Self::Param(_) | Self::Expr(_) => replace(&self.mut_argument())
                .and_then(|argument| Self::of_bool(&argument))
                .unwrap_or_else(|| self.clone()),
            closed => closed.clone(),
        }
    }

    /// The `Bool` binder this mutability reads, `None` when closed or an
    /// expression over more than one.
    #[must_use]
    pub fn binder(&self) -> Option<&crate::param_expr::ParamRef> {
        match self {
            Self::Param(binder) => Some(binder),
            Self::Immutable | Self::Mutable | Self::Expr(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
/// Checked reference type `!lit.ref<referent, origin, address_space>`:
/// referent, storage origin, access permission, and the address space its
/// storage lives in.
pub struct RefTy {
    pub referent: crate::types::Ty,
    pub origin: Origin,
    pub mutability: Mutability,
    pub address_space: crate::types::AddressSpaceSlot,
}

impl RefTy {
    /// Whether a pointer or `!lit.ref` under this reference's origin and
    /// mutability coerces to one under `expected`'s: a union expectation
    /// accepts any origin within it at no more than the permission held,
    /// and an unsafe-any one any origin at least its permission, and an
    /// immutable one the same storage at any permission; any other pair
    /// coerces only when their canonical parts
    /// ([`Origin::canonical_pointer_parts`]) are equal, and two origins no
    /// pointer holds only when equal.
    #[must_use]
    pub fn provenance_coerces_to(&self, expected: &Self) -> bool {
        provenance_coerces(
            &self.origin,
            &self.mutability,
            &expected.origin,
            &expected.mutability,
        )
    }

    /// The `!lit.ref<referent, *[0,index]>` of an argument a signature takes
    /// by address, over the signature's own `index`-th implicit origin, as
    /// upstream's `makeImplicitRefTypeForArg` makes it.
    #[must_use]
    pub const fn implicit(referent: crate::types::Ty, index: u32, mutability: Mutability) -> Self {
        Self {
            referent,
            origin: Origin::Implicit { depth: 0, index },
            mutability,
            address_space: crate::types::AddressSpaceSlot::GENERIC,
        }
    }

    /// Whether it is the type a signature gives an argument it takes by
    /// address without a `ref` clause: a `!lit.ref` over the argument's own
    /// implicit origin ([`Origin::Implicit`]).
    #[must_use]
    pub const fn over_implicit_origin(&self) -> bool {
        matches!(self.origin, Origin::Implicit { .. })
    }
}

/// An origin in a callable contract. Unlike [`Origin`], roots name parameter
/// slots rather than checker-local bindings, so the contract survives overload
/// storage and can be substituted with caller places.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SigOrigin {
    Self_,
    Param(usize),
    /// A concrete caller-side origin captured by an explicitly specialized
    /// function value. Unlike `Param`, this contract is no longer relative to
    /// the eventual call's argument slots.
    Bound(Origin),
    Static,
    /// `ImmUntrackedOrigin` / `MutUntrackedOrigin`: an exact origin that only
    /// an untracked actual (an untracked pointer's dereference) satisfies.
    Untracked {
        mutable: bool,
    },
    /// `ImmUnsafeAnyOrigin` / `MutUnsafeAnyOrigin`: any actual origin binds;
    /// only the permission is retained.
    UnsafeAny {
        mutable: bool,
    },
    Projected(Box<Self>, Vec<OriginSeg>),
    Union(Vec<Self>),
    Infer,
    /// Every origin a value of this type names once the callable's binders
    /// are bound: the source of a transfer effect whose body stores a value
    /// of a type over those binders. It is never a reference contract's
    /// origin.
    Carried(crate::types::Ty),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
/// Reference result or parameter contract retained in a callable signature:
/// the origins and the one address space a `ref[...]` clause names
/// (`AddressSpace.generic` when it names none).
pub struct RefSig {
    pub origin: SigOrigin,
    /// The clause's own, [`Mutability::unsolved`] where a call's argument
    /// decides it.
    pub mutability: Mutability,
    pub address_space: crate::types::AddressSpaceSlot,
}

impl RefSig {
    /// The origin binder a parameter's clause names alone when its `mut=`
    /// is a binder (`ref[o]` over `o: Origin[mut=m]`): the parameter's
    /// `!lit.ref<T, o>` handle is as mutable as `o`, `Mutability::Param(o)`.
    #[must_use]
    pub const fn mut_binder_origin(&self) -> Option<OriginParamId> {
        match (&self.origin, &self.mutability) {
            (SigOrigin::Bound(Origin::Param(id)), Mutability::Param(_)) => Some(*id),
            _ => None,
        }
    }
}

/// How a callee reaches the origins its argument types carry, apart from
/// those an [`OriginAccessSet`] refines: upstream's `NestedOriginAccess`,
/// without the modes only a `NestedOriginAccess` value names (R3690).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum NestedOriginAccess {
    /// As each origin allows: a mutable origin is reached mutably.
    #[default]
    Unrestricted,
    /// `@__unsafe_nested_origins_read_only`: immutably, as is a `ref`
    /// argument's own place whatever its clause. The body is trusted.
    UncheckedReadOnly,
    /// `@__unsafe_nested_origins_read_none`: not at all; a `ref` argument's
    /// own place is still reached immutably. The body is trusted.
    UncheckedReadNone,
}

/// The accesses a signature's `__accesses(...)` clause allows below one
/// origin, in place of every default access there: upstream's
/// `#lit.origin.access_set`. No access at all is `none`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OriginAccessSet {
    /// An argument's own storage (`Self_`, `Param`) or an origin the
    /// argument types name (`Bound`), never a projection.
    pub root: SigOrigin,
    pub accesses: Vec<OriginAccess>,
}

/// One access an [`OriginAccessSet`] allows: its set's root or a
/// projection of it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OriginAccess {
    pub origin: SigOrigin,
    /// Whether the access may write; `None` when the origin's own `mut`
    /// binder decides.
    pub mutable: Option<bool>,
}

/// What a signature says of the storage and origins its callee reaches, as
/// upstream's `FnOriginMetadataAttr` holds it. The default says nothing:
/// the conventions and types of the arguments decide.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AccessContract {
    pub nested: NestedOriginAccess,
    pub sets: Vec<OriginAccessSet>,
}

impl Origin {
    /// Construct a canonical union: flatten nesting, remove duplicates, and
    /// sort members independently of source order.
    ///
    /// # Panics
    ///
    /// Panics if the deduplicated member set is empty after the arity match
    /// selected the single-member arm.
    pub fn union(origins: impl IntoIterator<Item = Self>) -> Self {
        let mut members = Vec::new();
        for origin in origins {
            match origin {
                Self::Union(inner) => members.extend(inner),
                other => members.push(other),
            }
        }
        members.sort_by(cmp_origin);
        members.dedup();
        // An element is part of its base value, so a base member absorbs
        // the elements projected from it, as upstream's
        // `OriginUnionAttr::get` folds `union(x, x[elem 0])` to `x`.
        let mut members: Vec<Self> = members
            .iter()
            .filter(|member| {
                !std::iter::successors(member.element_base(), Self::element_base)
                    .any(|base| members.contains(&base))
            })
            .cloned()
            .collect();
        match members.len() {
            0 => Self::Union(Vec::new()),
            1 => members.pop().expect("one union member"),
            _ => Self::Union(members),
        }
    }

    /// Whether two origins may designate overlapping storage.
    pub fn overlaps(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::MutCast(left, _), right) => left.overlaps(right),
            (left, Self::MutCast(right, _)) => left.overlaps(right),
            (Self::Union(left), right) => left.iter().any(|item| item.overlaps(right)),
            (left, Self::Union(right)) => right.iter().any(|item| left.overlaps(item)),
            (Self::Place(left), Self::Place(right)) => places_overlap(left, right),
            (Self::Projected(left, _), right) => left.overlaps(right),
            (left, Self::Projected(right, _)) => left.overlaps(right),
            (Self::Param(left), Self::Param(right)) => left == right,
            (Self::SelfParam, Self::SelfParam) | (Self::Static, Self::Static) => true,
            // Untracked origins intentionally forfeit disjointness information.
            (left, right) if left.is_untracked() || right.is_untracked() => true,
            _ => false,
        }
    }
}

impl SigOrigin {
    /// Construct a canonical signature-origin union. Callable contracts are
    /// compared structurally, so union order and duplicate spelling must not
    /// make otherwise identical contracts differ. Canonicalization recurses
    /// through projected bases because those are the common nontrivial union
    /// members in reference-return signatures.
    ///
    /// # Panics
    ///
    /// Panics if the deduplicated member set is empty after the arity match
    /// selected the single-member arm.
    pub fn union(origins: impl IntoIterator<Item = Self>) -> Self {
        let mut members = Vec::new();
        for origin in origins {
            match canonical_sig_origin(origin) {
                Self::Union(inner) => members.extend(inner),
                other => members.push(other),
            }
        }
        members.sort_by(cmp_sig_origin);
        members.dedup();
        match members.len() {
            0 => Self::Union(Vec::new()),
            1 => members.pop().expect("one signature-origin union member"),
            _ => Self::Union(members),
        }
    }
}

/// `path` with the operand of each interior and element segment rewritten by
/// `rewrite`.
fn try_map_path_exprs(
    path: &[OriginSeg],
    rewrite: &mut dyn FnMut(
        &crate::param_expr::ParamExpr,
    )
        -> Result<crate::param_expr::ParamExpr, crate::param_expr::ParamError>,
) -> Result<Vec<OriginSeg>, crate::param_expr::ParamError> {
    path.iter()
        .map(|segment| match segment {
            OriginSeg::Interior(tag) => tag.try_map(&mut *rewrite).map(OriginSeg::Interior),
            OriginSeg::Element(index) => index.try_map(&mut *rewrite).map(OriginSeg::Element),
            other => Ok(other.clone()),
        })
        .collect()
}

/// Whether two projected owner places may designate overlapping storage in
/// some instance.
pub fn places_overlap(left: &OriginPlace, right: &OriginPlace) -> bool {
    left.may_overlap(right).is_some()
}

impl OriginPlace {
    /// Compare two places as upstream's `OriginPath::mayOverlap` compares
    /// accesses: `None` when they are disjoint, else the pairs of element
    /// indices any one of which being unequal makes them disjoint
    /// (`t[i][j]` and `t[k][l]` when `i != k` or `j != l`), empty when no
    /// such condition would. The comparison stops where either path ends: an
    /// access to a place covers all below it.
    #[must_use]
    pub fn may_overlap<'a>(
        &'a self,
        other: &'a Self,
    ) -> Option<Vec<(&'a ElementIndex, &'a ElementIndex)>> {
        if self.root != other.root {
            return None;
        }
        let mut unequal = Vec::new();
        for (left, right) in self.path.iter().zip(&other.path) {
            match (left, right) {
                (left, right) if left == right => {}
                (OriginSeg::AnyIndex | OriginSeg::Subtree, _)
                | (_, OriginSeg::AnyIndex | OriginSeg::Subtree) => {}
                (OriginSeg::Element(left), OriginSeg::Element(right))
                    if left.known().is_none() || right.known().is_none() =>
                {
                    unequal.push((left, right));
                }
                _ => return None,
            }
        }
        Some(unequal)
    }
}

/// Whether a reference under `from`'s origin and mutability coerces to one
/// under `to`'s ([`RefTy::provenance_coerces_to`]).
pub fn provenance_coerces(
    from: &Origin,
    from_mutability: &Mutability,
    to: &Origin,
    to_mutability: &Mutability,
) -> bool {
    let Some((origin, own)) = from.canonical_pointer_parts(from_mutability) else {
        return from == to && from_mutability == to_mutability;
    };
    if let Origin::Union(members) = to.uncast()
        && members.iter().all(concrete_union_member)
    {
        return union_provenance_coerces(&origin, &own, members, to_mutability);
    }
    match to.canonical_pointer_parts(to_mutability) {
        // An unsafe-any expectation (`ImmPointer[T, _]`) accepts any
        // provenance whose permission is at least its own.
        Some((Origin::UnsafeAny { mutable }, _)) => !mutable || own.known() == Some(true),
        // An immutable expectation accepts its own storage at any
        // permission (upstream's `@implicit` `Pointer.__init__(other:
        // Pointer) -> Pointer[T, ImmOrigin(other.origin)]`), the immutable
        // untracked one any untracked pointer; every other binds its own
        // storage or a field or element projection of it.
        Some((expected, expected_own)) if !matches!(origin, Origin::Union(_)) => {
            (origin.is_specialized_within(&expected)
                && (own == expected_own || expected_own == Mutability::Immutable))
                || (expected == Origin::Untracked { mutable: false }
                    && matches!(origin, Origin::Untracked { .. }))
        }
        _ => from == to && from_mutability == to_mutability,
    }
}

impl Origin {
    /// The origin a trailing element projection is taken from, `None` when
    /// this origin ends in no element projection.
    fn element_base(&self) -> Option<Self> {
        match self {
            Self::Place(place) => match place.path.split_last() {
                Some((OriginSeg::Element(_), path)) => Some(Self::Place(OriginPlace {
                    root: place.root,
                    path: path.to_vec(),
                })),
                _ => None,
            },
            Self::Projected(base, path) => match path.split_last() {
                Some((OriginSeg::Element(_), [])) => Some((**base).clone()),
                Some((OriginSeg::Element(_), path)) => {
                    Some(Self::Projected(base.clone(), path.to_vec()))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// One interior, element, or subtree projection step below this
    /// origin: a place
    /// extends its path, an origin binder or the receiver becomes
    /// [`Origin::Projected`], and nothing projects below a `_subtree` or an
    /// origin naming no tracked storage.
    fn project(&self, segment: &OriginSeg) -> Option<Self> {
        let below = |path: &[OriginSeg]| {
            (!matches!(path.last(), Some(OriginSeg::Subtree)))
                .then(|| path.iter().cloned().chain([segment.clone()]).collect())
        };
        match self {
            Self::Place(place) => Some(Self::Place(OriginPlace {
                root: place.root,
                path: below(&place.path)?,
            })),
            Self::Param(_) | Self::SelfParam | Self::Implicit { .. } => Some(Self::Projected(
                Box::new(self.clone()),
                vec![segment.clone()],
            )),
            Self::Of(id) => Self::Param(*id).project(segment),
            Self::Projected(base, path) => Some(Self::Projected(base.clone(), below(path)?)),
            Self::Union(members) => members
                .iter()
                .map(|member| member.project(segment))
                .collect::<Option<Vec<_>>>()
                .map(Self::union),
            Self::MutCast(inner, mutability) => inner
                .project(segment)
                .map(|origin| Self::mut_cast(origin, mutability.clone())),
            Self::Static | Self::Untracked { .. } | Self::UnsafeAny { .. } | Self::Unbound => None,
        }
    }
}

/// Upstream's `ImmStaticOrigin` attribute, the static constants' field of
/// the static origin.
const STATIC_CONSTANTS_ORIGIN: &str =
    "#lit.origin.field<#lit.static.origin : !lit.origin<false>, \"__constants__\">";

/// Whether a union member designates storage no call site substitutes: a
/// place, or a static, untracked, or unsafe-any origin, under any cast.
fn concrete_union_member(origin: &Origin) -> bool {
    matches!(
        origin.uncast(),
        Origin::Place(_) | Origin::Static | Origin::Untracked { .. } | Origin::UnsafeAny { .. }
    )
}

/// Whether a provenance whose parts are `origin` and `own` coerces to the
/// union of concrete `members` at `mutability`: its storage lies within
/// the union, and it holds at least the union's permission (exactly a
/// symbolic one).
fn union_provenance_coerces(
    origin: &Origin,
    own: &Mutability,
    members: &[Origin],
    mutability: &Mutability,
) -> bool {
    origin.uncast().coerces_to(&Origin::Union(members.to_vec()))
        && match mutability {
            Mutability::Immutable => true,
            Mutability::Mutable => own.known() == Some(true),
            Mutability::Param(_) | Mutability::Expr(_) => own == mutability,
        }
}

fn cmp_origin(left: &Origin, right: &Origin) -> Ordering {
    const fn tag(origin: &Origin) -> u8 {
        match origin {
            Origin::Param(_) => 0,
            Origin::Place(_) => 1,
            Origin::Static => 2,
            Origin::Untracked { .. } => 3,
            Origin::Union(_) => 4,
            Origin::SelfParam => 5,
            Origin::Unbound => 6,
            Origin::MutCast(..) => 7,
            Origin::Projected(..) => 8,
            Origin::UnsafeAny { .. } => 9,
            Origin::Of(_) => 10,
            Origin::Implicit { .. } => 11,
        }
    }
    tag(left)
        .cmp(&tag(right))
        .then_with(|| match (left, right) {
            (Origin::Param(a), Origin::Param(b)) | (Origin::Of(a), Origin::Of(b)) => a.cmp(b),
            (Origin::Place(a), Origin::Place(b)) => a.cmp(b),
            (Origin::Untracked { mutable: a }, Origin::Untracked { mutable: b })
            | (Origin::UnsafeAny { mutable: a }, Origin::UnsafeAny { mutable: b }) => a.cmp(b),
            (
                Origin::Implicit {
                    depth: a,
                    index: a_index,
                },
                Origin::Implicit {
                    depth: b,
                    index: b_index,
                },
            ) => (a, a_index).cmp(&(b, b_index)),
            (Origin::Projected(a, a_path), Origin::Projected(b, b_path)) => {
                cmp_origin(a, b).then_with(|| a_path.cmp(b_path))
            }
            (Origin::MutCast(a, a_mut), Origin::MutCast(b, b_mut)) => {
                cmp_origin(a, b).then_with(|| cmp_lit_origin_mut(a_mut, b_mut))
            }
            (Origin::Union(a), Origin::Union(b)) => a.len().cmp(&b.len()).then_with(|| {
                a.iter()
                    .zip(b)
                    .map(|(x, y)| cmp_origin(x, y))
                    .find(|ordering| !ordering.is_eq())
                    .unwrap_or(Ordering::Equal)
            }),
            _ => Ordering::Equal,
        })
}

fn cmp_lit_origin_mut(left: &LitOriginMut, right: &LitOriginMut) -> Ordering {
    match (left, right) {
        (LitOriginMut::Known(a), LitOriginMut::Known(b)) => a.cmp(b),
        (LitOriginMut::Known(_), LitOriginMut::Expr(_)) => Ordering::Less,
        (LitOriginMut::Expr(_), LitOriginMut::Known(_)) => Ordering::Greater,
        (LitOriginMut::Expr(a), LitOriginMut::Expr(b)) => a.to_string().cmp(&b.to_string()),
    }
}

fn canonical_sig_origin(origin: SigOrigin) -> SigOrigin {
    match origin {
        SigOrigin::Projected(base, path) => {
            SigOrigin::Projected(Box::new(canonical_sig_origin(*base)), path)
        }
        SigOrigin::Union(members) => SigOrigin::union(members),
        other => other,
    }
}

fn cmp_sig_origin(left: &SigOrigin, right: &SigOrigin) -> Ordering {
    const fn tag(origin: &SigOrigin) -> u8 {
        match origin {
            SigOrigin::Self_ => 0,
            SigOrigin::Param(_) => 1,
            SigOrigin::Bound(_) => 2,
            SigOrigin::Static => 3,
            SigOrigin::Untracked { .. } => 4,
            SigOrigin::Projected(_, _) => 5,
            SigOrigin::Infer => 6,
            SigOrigin::Union(_) => 7,
            SigOrigin::UnsafeAny { .. } => 8,
            SigOrigin::Carried(_) => 9,
        }
    }

    tag(left)
        .cmp(&tag(right))
        .then_with(|| match (left, right) {
            (SigOrigin::Param(a), SigOrigin::Param(b)) => a.cmp(b),
            (SigOrigin::Bound(a), SigOrigin::Bound(b)) => cmp_origin(a, b),
            (SigOrigin::Untracked { mutable: a }, SigOrigin::Untracked { mutable: b })
            | (SigOrigin::UnsafeAny { mutable: a }, SigOrigin::UnsafeAny { mutable: b }) => {
                a.cmp(b)
            }
            (SigOrigin::Projected(a_base, a_path), SigOrigin::Projected(b_base, b_path)) => {
                cmp_sig_origin(a_base, b_base).then_with(|| a_path.cmp(b_path))
            }
            (SigOrigin::Union(a), SigOrigin::Union(b)) => a.len().cmp(&b.len()).then_with(|| {
                a.iter()
                    .zip(b)
                    .map(|(x, y)| cmp_sig_origin(x, y))
                    .find(|ordering| !ordering.is_eq())
                    .unwrap_or(Ordering::Equal)
            }),
            (SigOrigin::Carried(a), SigOrigin::Carried(b)) => a.to_string().cmp(&b.to_string()),
            _ => Ordering::Equal,
        })
}

thread_local! {
    static OWNERS_ENCODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The symbolic mutability of the `Bool` binder at `slot` of `f`.
    fn binder_mutability(slot: usize) -> Mutability {
        Mutability::param(crate::param_expr::ParamRef {
            id: crate::param_expr::ParamId::new("f", slot),
            name: "m".into(),
        })
    }

    fn place(root: u32, path: &[OriginSeg]) -> Origin {
        Origin::Place(OriginPlace {
            root: OwnerId(root),
            path: path.to_vec(),
        })
    }

    /// A call puts its operands' origins in the signature's implicit ones,
    /// through a union, a projection, and a cast, each canonical again. One
    /// it leaves open, and one of an enclosing signature, stay as they are.
    #[test]
    fn implicit_origins_take_the_operands() {
        let implicit = |depth, index| Origin::Implicit { depth, index };
        let field = |name: &str| OriginSeg::Field(name.to_string());
        let (x, y) = (place(1, &[]), place(2, &[field("n")]));
        let bind = |origin: &Origin| {
            origin.substitute_implicit(&|index| match index {
                0 => Some(x.clone()),
                1 => Some(y.clone()),
                2 => Some(Origin::Static),
                _ => None,
            })
        };
        assert_eq!(bind(&implicit(0, 0)), x);
        assert_eq!(bind(&implicit(0, 3)), implicit(0, 3));
        assert_eq!(bind(&implicit(1, 0)), implicit(1, 0));
        assert_eq!(
            bind(&Origin::Union(vec![implicit(0, 0), implicit(0, 1)])),
            Origin::union([x.clone(), y.clone()])
        );
        assert_eq!(
            bind(&Origin::Union(vec![implicit(0, 0), x.clone()])),
            x.clone()
        );
        assert_eq!(
            bind(&Origin::Projected(
                Box::new(implicit(0, 1)),
                vec![field("m")]
            )),
            place(2, &[field("n"), field("m")])
        );
        let cast = |base| Origin::MutCast(Box::new(base), LitOriginMut::Known(false));
        assert_eq!(bind(&cast(implicit(0, 0))), Origin::immutable(x.clone()));
        assert_eq!(bind(&cast(implicit(0, 2))), Origin::Static);
    }

    /// `unsafe_mut_cast` is canonical as the pin compares casts: the outer
    /// cast of a cast wins, a cast to the origin's own mutability is the
    /// origin, and an untracked origin takes the flag.
    #[test]
    fn mut_cast_canonicalizes() {
        let known = LitOriginMut::Known;
        let x = place(1, &[]);
        let imm = Origin::mut_cast(x.clone(), known(false));
        assert_eq!(imm, Origin::immutable(x.clone()));
        assert!(imm.is_immutable_cast());
        let flipped = Origin::mut_cast(imm.clone(), known(true));
        assert_eq!(flipped, Origin::MutCast(Box::new(x.clone()), known(true)));
        assert_eq!(flipped.static_mutability(), Some(true));
        assert_eq!(Origin::mut_cast(imm.clone(), known(false)), imm);
        assert!(!flipped.coerces_to(&imm) && !imm.coerces_to(&flipped));
        assert_eq!(
            Origin::mut_cast(Origin::Static, known(false)),
            Origin::Static
        );
        assert_eq!(
            Origin::mut_cast(Origin::Untracked { mutable: true }, known(false)),
            Origin::Untracked { mutable: false }
        );
        assert_eq!(
            Origin::mut_cast(Origin::Unbound, known(true)),
            Origin::Unbound
        );
        assert_eq!(flipped.to_string(), format!("{x}.unsafe_mut_cast[True]()"));
    }

    #[test]
    fn named_origin_attributes_round_trip() {
        // Upstream's named origins are these raw attributes: the
        // mutability is the operand a `{}` hole holds, or the spelled one.
        for (origin, mutable) in [
            (Origin::UnsafeAny { mutable: true }, true),
            (Origin::Untracked { mutable: false }, false),
            (Origin::Static, false),
        ] {
            let attribute = origin.lit_attribute(mutable).expect("a named origin");
            let shape: String = attribute.split_whitespace().collect();
            assert_eq!(
                Origin::from_lit_attribute(&shape, None),
                Some((origin, mutable))
            );
        }
        assert_eq!(
            Origin::from_lit_attribute("#lit.origin.union<>:!lit.origin<{}>", Some(true)),
            Some((Origin::Untracked { mutable: true }, true))
        );
        // The static constants' origin is immutable, and another field of
        // the static origin is no named origin.
        let static_shape: String = STATIC_CONSTANTS_ORIGIN.split_whitespace().collect();
        assert_eq!(
            Origin::from_lit_attribute(&format!("{static_shape}:!lit.origin<{{}}>"), Some(true)),
            None
        );
        assert_eq!(
            Origin::from_lit_attribute(
                "#lit.origin.field<#lit.static.origin:!lit.origin<false>,\"x\">:!lit.origin<false>",
                None
            ),
            None
        );
        assert_eq!(Origin::Param(OriginParamId(0)).lit_attribute(true), None);
    }

    #[test]
    fn unions_are_flattened_deduplicated_and_ordered() {
        let a = place(1, &[]);
        let b = place(2, &[]);
        assert_eq!(
            Origin::union([b.clone(), Origin::union([a.clone(), b])]),
            Origin::Union(vec![a, place(2, &[])])
        );
    }

    #[test]
    fn concrete_capture_sets_are_ordered_and_write_subsumes_read() {
        let first = place(1, &[]);
        let second = place(2, &[]);
        assert_eq!(
            CaptureOriginSet::concrete([
                CaptureOrigin::read(second.clone()),
                CaptureOrigin::read(first.clone()),
                CaptureOrigin::write(first.clone()),
                CaptureOrigin::read(Origin::union([second.clone(), first.clone()])),
            ]),
            CaptureOriginSet(vec![
                CaptureOrigin::write(first),
                CaptureOrigin::read(second),
            ])
        );
    }

    #[test]
    fn signature_unions_order_projected_members_canonically() {
        let left = SigOrigin::Projected(
            Box::new(SigOrigin::Param(0)),
            vec![OriginSeg::Field("value".into())],
        );
        let right = SigOrigin::Projected(
            Box::new(SigOrigin::Param(1)),
            vec![OriginSeg::Field("value".into())],
        );
        assert_eq!(
            SigOrigin::union([right.clone(), left.clone(), right]),
            SigOrigin::Union(vec![
                left,
                SigOrigin::Projected(
                    Box::new(SigOrigin::Param(1)),
                    vec![OriginSeg::Field("value".into())],
                )
            ])
        );
    }

    #[test]
    fn projected_places_use_prefix_and_wildcard_overlap() {
        let field_a = OriginSeg::Field("a".into());
        let field_b = OriginSeg::Field("b".into());
        assert!(place(1, &[]).overlaps(&place(1, std::slice::from_ref(&field_a))));
        assert!(!place(1, std::slice::from_ref(&field_a)).overlaps(&place(1, &[field_b])));
        assert!(place(1, &[OriginSeg::AnyIndex]).overlaps(&place(1, &[field_a])));
        assert!(!place(1, &[]).overlaps(&place(2, &[])));
    }

    #[test]
    fn clone_binder_re_applies_an_interior_or_subtree_projection() {
        let binder = OriginParamId(7);
        let field = OriginSeg::Field("items".into());
        let element = OriginSeg::Interior("element".into());
        let projected = place(1, &[field.clone(), element.clone(), OriginSeg::Subtree]);
        assert_eq!(
            projected.clone_binder_for_place(binder),
            Some(Origin::Projected(
                Box::new(Origin::Param(binder)),
                vec![element.clone(), OriginSeg::Subtree],
            ))
        );
        assert_eq!(
            place(1, std::slice::from_ref(&field)).clone_binder_for_place(binder),
            Some(Origin::Param(binder))
        );
        assert_eq!(
            projected.without_projection(&[element.clone(), OriginSeg::Subtree]),
            Some(place(1, std::slice::from_ref(&field)))
        );
        assert_eq!(projected.without_projection(&[]), Some(projected));
        assert!(
            place(1, std::slice::from_ref(&element))
                .without_projection(&[OriginSeg::Subtree])
                .is_none()
        );
        assert!(
            place(1, &[element, field])
                .clone_binder_for_place(binder)
                .is_none()
        );
        assert!(
            Origin::Param(binder)
                .clone_binder_for_place(binder)
                .is_none()
        );
    }

    #[test]
    fn canonical_pointer_parts_are_fixed_points_and_casts_resolve() {
        let id = OriginParamId(3);
        let symbolic = binder_mutability(1);
        let projections: [&[OriginSeg]; 4] = [
            &[OriginSeg::Interior("element".into())],
            &[
                OriginSeg::Interior("bytes".into()),
                OriginSeg::Interior("element".into()),
            ],
            &[OriginSeg::Subtree],
            &[OriginSeg::Interior("element".into()), OriginSeg::Subtree],
        ];
        let mut canonical = Vec::new();
        for mutable in [false, true] {
            let mutability = Mutability::of(mutable);
            canonical.push((
                Origin::mut_cast(Origin::Static, LitOriginMut::Known(mutable)),
                mutability.clone(),
            ));
            canonical.push((Origin::Untracked { mutable }, mutability.clone()));
            canonical.push((Origin::UnsafeAny { mutable }, mutability));
        }
        for mutability in [Mutability::Mutable, Mutability::Immutable, symbolic] {
            canonical.push((
                place(1, &[OriginSeg::Field("a".into()), OriginSeg::Subtree]),
                mutability.clone(),
            ));
            for base in [Origin::Param(id), Origin::SelfParam] {
                canonical.push((base.clone(), mutability.clone()));
                for path in projections {
                    canonical.push((
                        Origin::Projected(Box::new(base.clone()), path.to_vec()),
                        mutability.clone(),
                    ));
                }
            }
        }
        for (origin, mutability) in canonical {
            assert_eq!(
                origin.canonical_pointer_parts(&mutability),
                Some((origin.clone(), mutability)),
                "{origin:?}"
            );
        }
        assert_eq!(
            Origin::immutable(Origin::Param(id)).canonical_pointer_parts(&Mutability::Mutable),
            Some((Origin::Param(id), Mutability::Immutable))
        );
        for (origin, mutability) in [
            (Origin::Unbound, Mutability::Immutable),
            (Origin::Static, Mutability::Mutable),
            (Origin::Untracked { mutable: true }, Mutability::Immutable),
            (
                Origin::Projected(Box::new(Origin::Param(id)), Vec::new()),
                Mutability::Mutable,
            ),
            (
                Origin::Projected(
                    Box::new(Origin::Param(id)),
                    vec![OriginSeg::Subtree, OriginSeg::Interior("element".into())],
                ),
                Mutability::Mutable,
            ),
        ] {
            assert!(
                origin.canonical_pointer_parts(&mutability).is_none(),
                "{origin:?}"
            );
        }
    }

    #[test]
    fn projections_extend_places_and_wrap_binders_but_not_untracked_origins() {
        let binder = Origin::Param(OriginParamId(0));
        let element = OriginSeg::Interior("element".into());
        let interior = binder.owned_interior("element").expect("binder interior");
        assert_eq!(
            interior,
            Origin::Projected(Box::new(binder.clone()), vec![element.clone()])
        );
        let subtree = interior.subtree().expect("interior subtree");
        assert_eq!(
            subtree,
            Origin::Projected(
                Box::new(binder.clone()),
                vec![element.clone(), OriginSeg::Subtree]
            )
        );
        assert!(subtree.owned_interior("x").is_none());
        assert!(subtree.subtree().is_none());
        assert_eq!(
            Origin::SelfParam.subtree(),
            Some(Origin::Projected(
                Box::new(Origin::SelfParam),
                vec![OriginSeg::Subtree]
            ))
        );
        assert_eq!(
            place(1, &[]).owned_interior("element"),
            Some(place(1, std::slice::from_ref(&element)))
        );
        assert_eq!(
            Origin::immutable(binder.clone()).owned_interior("element"),
            Some(Origin::immutable(interior.clone()))
        );
        assert_eq!(
            Origin::union([binder.clone(), place(1, &[])]).owned_interior("element"),
            Some(Origin::union([interior.clone(), place(1, &[element])]))
        );
        for untracked in [
            Origin::Static,
            Origin::Untracked { mutable: true },
            Origin::UnsafeAny { mutable: false },
            Origin::Unbound,
        ] {
            assert!(untracked.owned_interior("element").is_none());
            assert!(untracked.subtree().is_none());
        }
        // A `_subtree` slot accepts the storage it projects, never the reverse,
        // and an interior projection is a distinct origin.
        let binder_subtree = binder.subtree().expect("binder subtree");
        assert!(binder.coerces_to(&binder_subtree));
        assert!(!binder_subtree.coerces_to(&binder));
        assert!(!binder.coerces_to(&interior));
        assert!(interior.coerces_to(&subtree));
        assert!(!Origin::UnsafeAny { mutable: true }.coerces_to(&binder));
    }

    /// A field or element projection, at any depth, is within its base,
    /// as upstream's `isSpecializedOriginWithin` walks; an interior, a
    /// subtree, a dynamic index, a sibling, or another root is not, and an
    /// owner is not within its own field.
    #[test]
    fn is_specialized_within_walks_fields_and_elements() {
        let field = |name: &str| OriginSeg::Field(name.into());
        let element = OriginSeg::Element(ElementIndex::Known(0));
        let owner = place(1, &[]);
        assert!(place(1, &[field("a")]).is_specialized_within(&owner));
        assert!(place(1, &[field("a"), field("b")]).is_specialized_within(&owner));
        assert!(
            place(1, &[field("a"), field("b")]).is_specialized_within(&place(1, &[field("a")]))
        );
        assert!(place(1, std::slice::from_ref(&element)).is_specialized_within(&owner));
        assert!(place(1, &[field("t"), element.clone()]).is_specialized_within(&owner));
        let binder = Origin::Param(OriginParamId(0));
        let projected = Origin::Projected(Box::new(binder.clone()), vec![element]);
        assert!(projected.is_specialized_within(&binder));

        assert!(
            !place(1, &[field("items"), OriginSeg::Interior("element".into())])
                .is_specialized_within(&owner)
        );
        assert!(!place(1, &[OriginSeg::Subtree]).is_specialized_within(&owner));
        assert!(!place(1, &[field("a")]).is_specialized_within(&place(1, &[field("b")])));
        assert!(!place(1, &[OriginSeg::AnyIndex]).is_specialized_within(&owner));
        assert!(!place(1, &[field("a")]).is_specialized_within(&place(2, &[])));
        assert!(!owner.is_specialized_within(&place(1, &[field("a")])));
        assert!(!Origin::UnsafeAny { mutable: true }.is_specialized_within(&owner));
    }

    #[test]
    fn interior_tags_are_distinct_but_remain_under_their_base() {
        let elements = OriginSeg::Interior("element".into());
        let values = OriginSeg::Interior("value".into());
        assert!(place(1, &[]).overlaps(&place(1, std::slice::from_ref(&elements))));
        assert!(!place(1, &[elements]).overlaps(&place(1, &[values])));
    }

    #[test]
    fn subtree_overlaps_every_descendant_of_its_base() {
        let field_a = OriginSeg::Field("a".into());
        let field_b = OriginSeg::Field("b".into());
        let subtree_at_a = place(1, &[field_a.clone(), OriginSeg::Subtree]);
        // The base itself, and anything below it, overlaps the subtree.
        assert!(subtree_at_a.overlaps(&place(1, std::slice::from_ref(&field_a))));
        assert!(subtree_at_a.overlaps(&place(
            1,
            &[field_a.clone(), field_b.clone(), OriginSeg::AnyIndex]
        )));
        assert!(subtree_at_a.overlaps(&place(
            1,
            &[field_a.clone(), OriginSeg::Interior("element".into())]
        )));
        // A sibling path and a foreign root stay disjoint.
        assert!(!subtree_at_a.overlaps(&place(1, std::slice::from_ref(&field_b))));
        assert!(!subtree_at_a.overlaps(&place(2, &[field_a])));
    }

    #[test]
    fn canonical_pointer_parts_strip_casts_and_keep_a_concrete_union() {
        let union = Origin::union([place(1, &[]), place(2, &[])]);
        assert_eq!(
            Origin::immutable(union.clone()).canonical_pointer_parts(&Mutability::Mutable),
            Some((union.clone(), Mutability::Immutable))
        );
        assert_eq!(
            union.canonical_pointer_parts(&Mutability::Mutable),
            Some((union, Mutability::Mutable))
        );
        let binder = Origin::union([place(1, &[]), Origin::Param(OriginParamId(2))]);
        assert_eq!(binder.canonical_pointer_parts(&Mutability::Mutable), None);
        assert_eq!(
            Origin::immutable(place(1, &[])).canonical_pointer_parts(&Mutability::Mutable),
            Some((place(1, &[]), Mutability::Immutable))
        );
        let symbolic = Origin::MutCast(
            Box::new(Origin::Param(OriginParamId(2))),
            LitOriginMut::Expr(crate::param_expr::ParamContext::shared().decl_ref(
                crate::param_expr::ParamId::new("f", 0),
                "m",
                crate::param_expr::MetaTy::value(crate::types::Ty::bool()),
            )),
        );
        let binder_mutability = binder_mutability(2);
        assert_eq!(
            symbolic.canonical_pointer_parts(&binder_mutability),
            Some((Origin::Param(OriginParamId(2)), binder_mutability.clone()))
        );
        let static_mutable = Origin::mut_cast(Origin::Static, LitOriginMut::Known(true));
        assert_eq!(
            static_mutable.canonical_pointer_parts(&Mutability::Mutable),
            Some((static_mutable, Mutability::Mutable))
        );
        assert_eq!(
            place(1, &[]).canonical_pointer_parts(&binder_mutability),
            Some((place(1, &[]), binder_mutability))
        );
    }

    #[test]
    fn a_union_provenance_coerces_to_a_wider_union_and_to_unsafe_any() {
        let union = Origin::union([place(1, &[]), place(2, &[])]);
        let wider = Origin::union([place(1, &[]), place(2, &[]), place(3, &[])]);
        let coerces = |to: &Origin, to_mutability| {
            provenance_coerces(&union, &Mutability::Mutable, to, to_mutability)
        };
        assert!(coerces(&union, &Mutability::Mutable));
        assert!(coerces(&wider, &Mutability::Immutable));
        assert!(coerces(
            &Origin::UnsafeAny { mutable: false },
            &Mutability::Immutable
        ));
        assert!(coerces(
            &Origin::UnsafeAny { mutable: true },
            &Mutability::Mutable
        ));
        assert!(!provenance_coerces(
            &union,
            &Mutability::Immutable,
            &Origin::UnsafeAny { mutable: true },
            &Mutability::Mutable,
        ));
        assert!(!coerces(&place(1, &[]), &Mutability::Immutable));
    }

    /// An element at the `Int` binder `i` of `f`, an index only an
    /// instantiation decides.
    fn binder_element() -> OriginSeg {
        OriginSeg::Element(ElementIndex::Expr(
            crate::param_expr::ParamContext::shared().decl_ref(
                crate::param_expr::ParamId::new("f", 0),
                "i",
                crate::param_expr::MetaTy::value(crate::types::Ty::int()),
            ),
        ))
    }

    #[test]
    fn elements_are_disjoint_only_at_two_closed_indices() {
        let first = OriginSeg::Element(ElementIndex::Known(0));
        let second = OriginSeg::Element(ElementIndex::Known(1));
        assert!(
            !place(1, std::slice::from_ref(&first))
                .overlaps(&place(1, std::slice::from_ref(&second)))
        );
        assert!(
            place(1, std::slice::from_ref(&first))
                .overlaps(&place(1, std::slice::from_ref(&first)))
        );
        // An element is part of its base, and a dynamic index may be any.
        assert!(place(1, std::slice::from_ref(&first)).overlaps(&place(1, &[])));
        assert!(place(1, std::slice::from_ref(&first)).overlaps(&place(1, &[OriginSeg::AnyIndex])));
        // A binder may be any index, so it is disjoint from a closed one only
        // where they are unequal. The same binder is always one element.
        let symbolic = place(1, &[binder_element()]);
        let closed = place(1, std::slice::from_ref(&first));
        assert!(symbolic.overlaps(&closed));
        assert!(symbolic.overlaps(&symbolic));
        let conditions = |left: &Origin, right: &Origin| match (left, right) {
            (Origin::Place(left), Origin::Place(right)) => {
                left.may_overlap(right).map(|unequal| unequal.len())
            }
            _ => unreachable!("both are places"),
        };
        assert_eq!(conditions(&symbolic, &closed), Some(1));
        assert_eq!(conditions(&symbolic, &symbolic), Some(0));
        // `t[i][i]` and `t[0][0]` are disjoint if either step is, and
        // `t[i][0]` and `t[0][1]` are whatever `i` is.
        assert_eq!(
            conditions(
                &place(1, &[binder_element(), binder_element()]),
                &place(1, &[first.clone(), first.clone()]),
            ),
            Some(2)
        );
        assert_eq!(
            conditions(
                &place(1, &[binder_element(), first.clone()]),
                &place(1, &[first, second]),
            ),
            None
        );
    }

    #[test]
    fn a_union_absorbs_the_elements_of_its_base_member() {
        let element = |index| OriginSeg::Element(ElementIndex::Known(index));
        assert_eq!(
            Origin::union([place(1, &[element(0)]), place(1, &[])]),
            place(1, &[])
        );
        assert_eq!(
            Origin::union([place(1, &[element(0), element(1)]), place(1, &[])]),
            place(1, &[])
        );
        let siblings = Origin::union([place(1, &[element(0)]), place(1, &[element(1)])]);
        assert!(matches!(siblings, Origin::Union(ref members) if members.len() == 2));
        let binder = Origin::Param(OriginParamId(2));
        assert_eq!(
            Origin::union([
                binder.element(ElementIndex::Known(0)).unwrap(),
                binder.clone()
            ]),
            binder
        );
    }

    #[test]
    fn an_element_index_folds_from_an_int_constant() {
        let context = crate::param_expr::ParamContext::shared();
        assert_eq!(
            ElementIndex::of(context.value_argument(crate::ct::CtValue::Int(2))),
            Ok(ElementIndex::Known(2))
        );
        assert!(ElementIndex::of(context.value_argument(crate::ct::CtValue::Bool(true))).is_err());
        assert_eq!(
            place(1, &[OriginSeg::Element(ElementIndex::Known(3))]).to_string(),
            "origin_of(#1.[3])"
        );
    }

    #[test]
    fn a_unions_mutability_is_the_and_of_its_members() {
        let [first, second] = [0, 1].map(binder_mutability);
        assert_eq!(first.and(&first), Some(first.clone()));
        assert_eq!(first.and(&Mutability::Mutable), Some(first.clone()));
        assert_eq!(
            Mutability::Immutable.and(&second),
            Some(Mutability::Immutable)
        );
        let both = first.and(&second).unwrap();
        assert_eq!(both.known(), None);
        assert_eq!(both.binder(), None);
        assert_eq!(
            Mutability::of_bool(&both.mut_argument()),
            Some(both.clone())
        );
        assert_eq!(Mutability::of_mut_argument(&both.mut_argument()), None);
    }
}
