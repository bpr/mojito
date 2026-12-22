//! Places, the modes a slot is used in, loans, captures, and the labels
//! of loops and `try`s.

use crate::value::Reg;
use mojito_hir::hir::VarId;
use mojito_types::origin::{Mutability, Origin, OriginSeg, RefTy};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};
use std::collections::HashMap;

/// How a variable is used at a given site (set from `^` and param conventions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UseMode {
    Copy,
    /// End the slot and move-initialize a new value from it.
    Move,
    BorrowShared,
    BorrowMut,
    /// End the slot and hand its storage to the register's consumer with no
    /// move initializer: an owned (`var`/`deinit`) parameter of the call that
    /// consumes the register, as Mojo's owned argument convention binds the
    /// caller's storage, or a conditional expression's result temporary,
    /// which its consumer takes as any other rvalue, or a discard (`_ = x^`),
    /// whose slot destroys the storage in place. Ownership treats it
    /// exactly as [`UseMode::Move`].
    Forward,
}

impl UseMode {
    /// Whether the use ends the slot: [`UseMode::Move`] or
    /// [`UseMode::Forward`].
    pub const fn moves(self) -> bool {
        matches!(self, Self::Move | Self::Forward)
    }
}

/// One step of a **place** projection: a field of a struct, or a subscript.
///
/// A place is a *writable location* — a root variable followed by projections
/// — as opposed to an rvalue (a computed register). This mirrors `rustc` MIR's
/// `Place`/`Projection` split, and is what a write / read-modify-write
/// targets.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum Proj {
    Field(String),
    Index(Reg), // the subscript index, flattened to a register (evaluated once)
    /// A statically selected element of compiler-private heterogeneous Tuple
    /// storage. Unlike [`Proj::Index`], distinct constant indices are disjoint
    /// ownership paths, so moving element 0 does not move element 1.
    ConstIndex(usize),
    /// Payload of a checked `Variant` alternative.  The tag is static; runtime
    /// navigation traps if the active alternative differs.
    Variant(mojito_types::types::VariantIndex),
    /// `rebind[Dest](place)`: the same storage addressed at `Dest`, the
    /// step's `projection_tys` entry, as upstream's reference `rebind`
    /// applies `kgen.rebind` to the pointer it returns. Storage, ownership,
    /// and execution read through it ([`MirPlace::storage`]); the elaborator
    /// judges and erases it, so concrete MIR never holds one.
    Rebind,
    /// Upstream's `lit.ref.struct.ger` at an index: the field of a struct
    /// that is still a parameter, or at an index that is (a `comptime for`
    /// variable), which `reflect[T].field_ref[idx](s)` designates. Its type
    /// is the step's `projection_tys` entry, dependent on the index; the
    /// elaborator closes it to [`Proj::Field`] per instance, so concrete MIR
    /// never holds one.
    FieldAt(mojito_types::param_expr::ParamExpr),
}

/// A writable location: a root variable plus a chain of projections
/// (`p.items[i].x` = root `p`, proj `[Field("items"), Index(i), Field("x")]`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MirPlace {
    pub root: VarId,
    /// Checked type of the root slot before projections. `None` is permitted only
    /// for compatibility HIR built without a `CheckedProgram`; production MIR
    /// verification rejects it.
    pub root_ty: Option<Ty>,
    pub proj: Vec<Proj>,
    /// Result type after each corresponding projection in `proj`.
    pub projection_tys: Vec<Ty>,
    /// Checked type of the designated storage after all projections.
    pub ty: Option<Ty>,
    /// The local reference through which this place is accessed. `None` means
    /// direct owner access. This is static metadata ignored by the VM.
    pub through: Option<VarId>,
}

impl MirPlace {
    pub fn root(root: VarId, ty: Option<Ty>) -> Self {
        Self {
            root,
            root_ty: ty.clone(),
            proj: Vec::new(),
            projection_tys: Vec::new(),
            ty,
            through: None,
        }
    }

    pub fn project(&mut self, projection: Proj, ty: Ty) {
        self.proj.push(projection);
        self.projection_tys.push(ty.clone());
        self.ty = Some(ty);
    }

    /// This place followed by a [`Proj::Rebind`] step to `dest`, unless it
    /// is already at `dest`: the same storage, read and written at the
    /// type a `rebind[dest](e)` names, as upstream's reference overload
    /// rebinds the pointer it returns.
    #[must_use]
    pub fn rebound(mut self, dest: &Ty) -> Self {
        if self.ty.as_ref() != Some(dest) {
            self.project(Proj::Rebind, dest.clone());
        }
        self
    }

    pub const fn is_typed(&self) -> bool {
        self.root_ty.is_some() && self.ty.is_some() && self.proj.len() == self.projection_tys.len()
    }

    /// The type of the storage this place designates: its own, else its
    /// last projection's, else its root's (the place's or `var_tys`') when
    /// it projects nothing.
    pub fn storage_ty<'a, S: std::hash::BuildHasher>(
        &'a self,
        var_tys: &'a HashMap<VarId, Ty, S>,
    ) -> Option<&'a Ty> {
        self.ty
            .as_ref()
            .or_else(|| self.projection_tys.last())
            .or_else(|| {
                self.proj
                    .is_empty()
                    .then(|| self.root_ty.as_ref().or_else(|| var_tys.get(&self.root)))
                    .flatten()
            })
    }

    /// The storage this place designates: every [`Proj::Rebind`] step and
    /// its type removed, the terminal type kept. Borrowed when the place has
    /// no such step, as every concrete place.
    pub fn storage(&self) -> std::borrow::Cow<'_, Self> {
        if !self.proj.iter().any(|step| matches!(step, Proj::Rebind)) {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut storage = self.clone();
        let mut types = std::mem::take(&mut storage.projection_tys).into_iter();
        let (proj, projection_tys) = std::mem::take(&mut storage.proj)
            .into_iter()
            .zip(types.by_ref())
            .filter(|(step, _)| !matches!(step, Proj::Rebind))
            .unzip();
        storage.proj = proj;
        storage.projection_tys = projection_tys;
        storage.projection_tys.extend(types);
        std::borrow::Cow::Owned(storage)
    }

    /// The steps that select storage: every step but a [`Proj::Rebind`].
    pub fn steps(&self) -> std::iter::Filter<std::slice::Iter<'_, Proj>, fn(&&Proj) -> bool> {
        self.proj
            .iter()
            .filter(|step| !matches!(step, Proj::Rebind))
    }

    /// Whether this place designates its whole root, rebound or not.
    pub fn is_whole_root(&self) -> bool {
        self.proj.iter().all(|step| matches!(step, Proj::Rebind))
    }

    /// The path of the owned part this place names directly in its root
    /// slot: fields and tuple elements, at least one, and no reference on
    /// the way.
    pub fn owned_path(&self) -> Option<Vec<OwnedStep>> {
        if self.through.is_some() || self.proj.is_empty() {
            return None;
        }
        self.proj
            .iter()
            .map(|step| match step {
                Proj::Field(name) => Some(OwnedStep::Field(name.clone())),
                Proj::ConstIndex(index) => Some(OwnedStep::Element(*index)),
                _ => None,
            })
            .collect()
    }
}

/// One step of the path to an owned part of a slot ([`MirPlace::owned_path`]):
/// a field, or an element of compiler-private tuple storage.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OwnedStep {
    Field(String),
    Element(usize),
}

/// Canonical, runtime-erased identity of an interior storage generation after
/// stable checker owners have been mapped to MIR slots.
///
/// `Interior` path segments are invalidation domains; ordinary field/index
/// segments retain field sensitivity.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct MirInteriorOrigin {
    pub root: VarId,
    pub path: Vec<OriginSeg>,
}

/// One owner dependency carried by a reference or reference-bearing value.
///
/// `place` is the executable target; `interior` is the distinct analytical
/// generation identity when the target lives behind container-owned storage. A
/// `shared` loan (a `Pointer(to=place)` alias) never conflicts with another
/// shared loan of overlapping storage; against owner accesses and exclusive
/// loans it is an ordinary borrow. A `setup` loan keeps its owner live and
/// carries its interior generation, but excludes no access and no other
/// loan, and each read through it reads its owner, so a move of the owner
/// before the reference's last use is a use of a moved value. A by-value
/// call operand's lvalue holds one until its call's setup reads it, and a
/// `ref` binding's slot holds one for its whole life: upstream's `ref`
/// binding names an origin rather than borrowing exclusively.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MirLoan {
    pub place: MirPlace,
    pub mutable: bool,
    pub interior: Option<MirInteriorOrigin>,
    pub shared: bool,
    pub setup: bool,
}

/// One captured place of a `MirInstr::MakeClosure`: a reference to it,
/// which the lifted body takes as a leading reference parameter.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MirClosureCapture {
    pub place: MirPlace,
}

/// A static access to owner storage performed by a callable environment while
/// executing a call. Origin paths deliberately retain abstract indices; the VM
/// never interprets this metadata.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MirCaptureAccess {
    pub root: VarId,
    pub path: Vec<OriginSeg>,
    pub access: mojito_types::origin::CaptureAccess,
}

/// The label of a `MirInstr::Loop`: upstream's string attribute, spelled
/// as a number. Labels need not be unique; a labeled `break`/`continue`
/// targets the nearest enclosing loop carrying it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct LoopLabel(pub u32);

impl LoopLabel {
    /// Upstream's `inlined_cf_scope`: the label of the loop
    /// `inline-parametric` wraps every inlined body in, whose returns
    /// become breaks of it. No source loop carries it, so such a break
    /// leaves every loop of the callee's own; wrappers nested by inlining
    /// share it, as upstream's do, each break leaving the nearest.
    pub const INLINED_CF_SCOPE: Self = Self(u32::MAX);

    /// Upstream's `param_for_outer`: the label of the loop the elaborator
    /// makes of an unrolled `comptime for`, whose `comptime.for.break`s
    /// become breaks of it; the loop of each iteration inside it is
    /// unlabeled, and each `comptime.for.continue` breaks that one. No
    /// source loop carries it, and the loops of nested `comptime for`s share
    /// it, each break leaving the nearest.
    pub const PARAM_FOR_OUTER: Self = Self(u32::MAX - 1);
}

/// The label of a `MirInstr::Try`: `LowerSemanticCF`'s `try<N>`, spelled
/// as a number. A `MirTerm::TryRaise` carrying it raises to the nearest
/// enclosing `try` carrying it whose body holds the raise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TryLabel(pub u32);

/// The executable capability a `MakeRef` of the complete typed `place`
/// produces.
///
/// A projection through an existing capability preserves that
/// capability's permission; borrowing ordinary storage creates a new handle
/// with the requested permission (mutable for legacy unchecked HIR).
/// `binds_root` says whether the root slot is a `ref` binding
/// (MIR's `MirFunction::binds_reference`): only then is a reference-typed root
/// an existing capability, as upstream decides from the declaration; any
/// other root is ordinary storage, a reference value among them.
pub fn mir_place_handle_ty(
    place: &MirPlace,
    binds_root: bool,
    requested: Option<Mutability>,
) -> Option<Ty> {
    let storage = place.ty.clone()?;
    let root = place.root_ty.as_ref()?;
    let source_mutability = match root.kind() {
        TyKind::Ref(reference) if binds_root => Some(reference.mutability.clone()),
        // The whole of a pointer slot is the pointer itself unless the place
        // is reached through it.
        pointer
            if (!place.is_whole_root() || place.through == Some(place.root))
                && let Some(reference) = pointer.pointer_lit_ref() =>
        {
            reference
                .origin
                .pointer_loan_origin()
                .map(|_| reference.mutability)
        }
        _ => None,
    };
    if source_mutability.is_some() && place.is_whole_root() {
        return Some(root.clone());
    }
    let mutability = source_mutability
        .or(requested)
        .unwrap_or(Mutability::Mutable);
    Some(
        TyKind::Ref(RefTy {
            referent: storage,
            origin: Origin::Untracked {
                mutable: mutability != Mutability::Immutable,
            },
            mutability,
            address_space: AddressSpaceSlot::GENERIC,
        })
        .into(),
    )
}

/// Whether the storage `place` designates holds a reference that a read
/// goes through and a borrow forwards.
///
/// It is MIR's form of the checker's `place_reference_storage`, decided
/// from the binding as upstream decides it: a whole root holds one when it
/// is a `ref` binding (`binds_root`, upstream's `!lit.ref` binding) and the
/// place designates its slot, of reference type, rather than the referent
/// read through it. No member or element holds one by declaration: a
/// `!lit.ref` field holds a reference value.
pub fn place_holds_reference(place: &MirPlace, binds_root: bool) -> bool {
    binds_root
        && place.proj.is_empty()
        && place
            .ty
            .as_ref()
            .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_)))
}

/// The value an operand read or addressed at `place` passes.
///
/// It is the place's type, or the referent of the reference the place
/// holds as a `ref` binding ([`place_holds_reference`]), which a call
/// forwards rather than addresses again.
#[must_use]
pub fn place_value_ty(place: &MirPlace, binds_root: bool) -> Option<&Ty> {
    let ty = place.ty.as_ref()?;
    Some(match ty.kind() {
        TyKind::Ref(reference) if place_holds_reference(place, binds_root) => &reference.referent,
        _ => ty,
    })
}

/// How a `ref` binding lends the reference it holds ([`stored_handle`]):
/// a `ref.make` of `place`, the binding's slot reached through itself,
/// typed `handle` is the binding's own handle.
#[derive(Clone, Debug)]
pub struct StoredHandle {
    pub place: MirPlace,
    pub handle: Ty,
}

/// How `place` lends the reference it holds to a callee wanting it as
/// mutable as `mutability`; `None` when `place` holds no reference.
///
/// Whether `place` holds one is decided from the binding
/// ([`place_holds_reference`]): `binds_root` says whether its root is a
/// `ref` binding, whose slot is reached through itself, as a runtime
/// alias's read forms it, and lends its own handle as mutable as
/// `mutability`.
pub fn stored_handle(
    place: &MirPlace,
    binds_root: bool,
    mutability: Mutability,
) -> Option<StoredHandle> {
    if !place_holds_reference(place, binds_root) {
        return None;
    }
    let mut handle_place = place.clone();
    handle_place.through = place.through.or(Some(place.root));
    let handle = mir_place_handle_ty(&handle_place, binds_root, Some(mutability))?;
    Some(StoredHandle {
        place: handle_place,
        handle,
    })
}

/// The type of the mutable reference a `deinit` call consumes `place`,
/// of type `ty`, through; `binds_root` says whether its root is a `ref`
/// binding.
pub fn consumed_place_handle(place: &MirPlace, binds_root: bool, ty: Ty) -> Ty {
    mir_place_handle_ty(place, binds_root, Some(Mutability::Mutable)).unwrap_or_else(|| {
        TyKind::Ref(RefTy {
            referent: ty,
            origin: Origin::Untracked { mutable: true },
            mutability: Mutability::Mutable,
            address_space: AddressSpaceSlot::GENERIC,
        })
        .into()
    })
}

/// A place's types are shared handles, so a place is its two lists and a
/// few words.
const _: () = assert!(std::mem::size_of::<MirPlace>() <= 80);
