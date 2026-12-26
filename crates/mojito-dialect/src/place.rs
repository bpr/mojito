//! Places, the modes a slot is used in, loans, and the labels of loops
//! and `try`s.
//!
//! A place holds its types as handles, a step's index as the attribute its
//! op carries, and an interior origin's path as the `lit` origin segments
//! of [`crate::lit::origin`], as upstream's `LValue` holds an `mlir::Value`
//! of a `!lit.ref`: whoever builds one imports first, and an op's place is
//! read out of it as it is.

use mojito_common::slot::VarId;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use crate::kgen::memory::GepIndex;
use crate::kgen::param::ParamAttr;
use crate::lit::origin::PayloadSeg;
use crate::lit::types::{OriginMutSlot, RefType};
use crate::pop::memory::pointer_struct;
use crate::types::{dyn_cast, isa};
use crate::value::Reg;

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
#[derive(Debug, Clone)]
pub enum Proj {
    Field(String),
    Index(Reg), // the subscript index, flattened to a register (evaluated once)
    /// A statically selected element of compiler-private heterogeneous Tuple
    /// storage. Unlike [`Proj::Index`], distinct constant indices are disjoint
    /// ownership paths, so moving element 0 does not move element 1.
    ConstIndex(usize),
    /// Payload of a checked `Variant` alternative.  The tag is static; runtime
    /// navigation traps if the active alternative differs.
    Variant(GepIndex),
    /// `rebind[Dest](place)`: the same storage addressed at `Dest`, the step's
    /// `projection_tys` entry, as upstream's reference `rebind` applies
    /// `kgen.rebind` to the pointer it returns. Storage, ownership, and
    /// execution read through it ([`Place::steps`]); the elaborator judges
    /// and erases it, so concrete ops never hold one.
    Rebind,
    /// Upstream's `lit.ref.struct.ger` at an index: the field of a struct that
    /// is still a parameter, or at an index that is (a `comptime for`
    /// variable), which `reflect[T].field_ref[idx](s)` designates. Its type is
    /// the step's `projection_tys` entry, dependent on the index; the
    /// elaborator closes it to [`Proj::Field`] per instance, so concrete ops
    /// never hold one.
    FieldAt(ParamAttr),
}

/// A writable location: a root variable plus a chain of projections
/// (`p.items[i].x` = root `p`, proj `[Field("items"), Index(i), Field("x")]`).
#[derive(Debug, Clone)]
pub struct Place {
    pub root: VarId,
    /// Checked type of the root slot before projections. `None` is permitted
    /// only for compatibility HIR built without a `CheckedProgram`; the
    /// emitter types every place it builds.
    pub root_ty: Option<TypeHandle>,
    pub proj: Vec<Proj>,
    /// Result type after each corresponding projection in `proj`.
    pub projection_tys: Vec<TypeHandle>,
    /// Checked type of the designated storage after all projections.
    pub ty: Option<TypeHandle>,
    /// The local reference through which this place is accessed. `None` means
    /// direct owner access. This is static metadata ignored by the VM.
    pub through: Option<VarId>,
}

impl Place {
    pub const fn root(root: VarId, ty: Option<TypeHandle>) -> Self {
        Self {
            root,
            root_ty: ty,
            proj: Vec::new(),
            projection_tys: Vec::new(),
            ty,
            through: None,
        }
    }

    pub fn project(&mut self, projection: Proj, ty: TypeHandle) {
        self.proj.push(projection);
        self.projection_tys.push(ty);
        self.ty = Some(ty);
    }

    /// This place followed by a [`Proj::Rebind`] step to `dest`, unless it
    /// is already at `dest`: the same storage, read and written at the
    /// type a `rebind[dest](e)` names, as upstream's reference overload
    /// rebinds the pointer it returns.
    #[must_use]
    pub fn rebound(mut self, dest: TypeHandle) -> Self {
        if self.ty != Some(dest) {
            self.project(Proj::Rebind, dest);
        }
        self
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
}

/// One step of the path to an owned part of a slot: a field, or an element of compiler-private tuple storage.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OwnedStep {
    Field(String),
    Element(usize),
}

/// Canonical, runtime-erased identity of an interior storage generation after
/// stable checker owners have been mapped to slots.
///
/// `Interior` path segments are invalidation domains; ordinary field/index
/// segments retain field sensitivity.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InteriorOrigin {
    pub root: VarId,
    pub path: Vec<PayloadSeg>,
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
#[derive(Debug, Clone)]
pub struct PlaceLoan {
    pub place: Place,
    pub mutable: bool,
    pub interior: Option<InteriorOrigin>,
    pub shared: bool,
    pub setup: bool,
}

/// The label of an `hlcf.loop`: upstream's string attribute, spelled as a
/// number. Labels need not be unique; a labeled `break`/`continue` targets the
/// nearest enclosing loop carrying it.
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

/// The label of a `lit.try`: `LowerSemanticCF`'s `try<N>`, spelled as a
/// number. A `lit.try_raise` carrying it raises to the nearest enclosing `try`
/// carrying it whose body holds the raise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TryLabel(pub u32);

/// The executable capability a `MakeRef` of the complete typed `place`
/// produces.
///
/// A projection through an existing capability preserves that capability's
/// permission; borrowing ordinary storage creates a new handle with the
/// requested permission (mutable for legacy unchecked HIR). `binds_root` says
/// whether the root slot is a `ref` binding: only then is a reference-typed
/// root an existing capability, as upstream decides from the declaration; any
/// other root is ordinary storage, a reference value among them.
pub fn place_handle_ty(
    ctx: &Context,
    place: &Place,
    binds_root: bool,
    requested: Option<OriginMutSlot>,
) -> Option<TypeHandle> {
    let storage = place.ty?;
    let root = place.root_ty?;
    // The whole of a pointer slot is the pointer itself unless the place is
    // reached through it.
    let through_pointer = !place.is_whole_root() || place.through == Some(place.root);
    let source_mutability = dyn_cast::<RefType>(ctx, root)
        .filter(|_| binds_root)
        .and_then(|reference| reference.origin.mutability(ctx))
        .or_else(|| {
            pointer_struct(ctx, root)
                .filter(|_| through_pointer)
                .and_then(|pointer| pointer.lent_mutability(ctx))
        });
    if source_mutability.is_some() && place.is_whole_root() {
        return Some(root);
    }
    let mutability = source_mutability
        .or(requested)
        .unwrap_or(OriginMutSlot::Known(true));
    Some(RefType::untracked(ctx, storage, mutability))
}

/// Whether the storage `place` designates holds a reference that a read
/// goes through and a borrow forwards.
///
/// It is the emitted form of the checker's `place_reference_storage`, decided
/// from the binding as upstream decides it: a whole root holds one when it is
/// a `ref` binding (`binds_root`, upstream's `!lit.ref` binding) and the place
/// designates its slot, of reference type, rather than the referent read
/// through it. No member or element holds one by declaration: a `!lit.ref`
/// field holds a reference value.
pub fn place_holds_reference(ctx: &Context, place: &Place, binds_root: bool) -> bool {
    binds_root && place.proj.is_empty() && place.ty.is_some_and(|ty| isa::<RefType>(ctx, ty))
}

/// The value an operand read or addressed at `place` passes.
///
/// It is the place's type, or the referent of the reference the place
/// holds as a `ref` binding ([`place_holds_reference`]), which a call
/// forwards rather than addresses again.
#[must_use]
pub fn place_value_ty(ctx: &Context, place: &Place, binds_root: bool) -> Option<TypeHandle> {
    let ty = place.ty?;
    dyn_cast::<RefType>(ctx, ty)
        .filter(|_| place_holds_reference(ctx, place, binds_root))
        .map_or(Some(ty), |reference| Some(reference.referent))
}

/// How a `ref` binding lends the reference it holds ([`stored_handle`]): a
/// `mojito.ref_make` of `place`, the binding's slot reached through itself,
/// typed `handle` is the binding's own handle.
#[derive(Clone, Debug)]
pub struct StoredHandle {
    pub place: Place,
    pub handle: TypeHandle,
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
    ctx: &Context,
    place: &Place,
    binds_root: bool,
    mutability: OriginMutSlot,
) -> Option<StoredHandle> {
    if !place_holds_reference(ctx, place, binds_root) {
        return None;
    }
    let mut handle_place = place.clone();
    handle_place.through = place.through.or(Some(place.root));
    let handle = place_handle_ty(ctx, &handle_place, binds_root, Some(mutability))?;
    Some(StoredHandle {
        place: handle_place,
        handle,
    })
}

/// The type of the mutable reference a `deinit` call consumes `place`,
/// of type `ty`, through; `binds_root` says whether its root is a `ref`
/// binding.
pub fn consumed_place_handle(
    ctx: &Context,
    place: &Place,
    binds_root: bool,
    ty: TypeHandle,
) -> TypeHandle {
    let mutable = OriginMutSlot::Known(true);
    place_handle_ty(ctx, place, binds_root, Some(mutable.clone()))
        .unwrap_or_else(|| RefType::untracked(ctx, ty, mutable))
}

/// A place's types are handles, so a place is its two lists and a few
/// words.
const _: () = assert!(std::mem::size_of::<Place>() <= 96);
