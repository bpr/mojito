//! The collectors a call builds for its callee's positional `*xs`: the
//! `VariadicList` of a homogeneous one and the `VariadicPack` of a
//! heterogeneous one, after upstream's `std/builtin/variadics.mojo`.
//!
//! For a homogeneous `*xs: T`, upstream's call addresses each element where
//! it lies, gathers the element references in a `!pop.array` in the
//! caller's frame, and passes the `VariadicList` its `@implicit`
//! constructor builds from that array's `!lit.ref`, a `Span[Pointer[
//! element_type, origin], ImmUntrackedOrigin]` over the array. The call
//! here does the same: a `!lit.ref` per element, their `!pop.array`
//! (`array.create`) stored in a slot of the caller's
//! (`__passed_varargs__`), and a `call` of the constructor on the slot's
//! `!lit.ref`. In a lowered body, which the elaborator extends, each such
//! slot is the `pop.stack_allocation` `lower-memory` makes of it.
//!
//! For a `read` or `mut` heterogeneous `*args: *Ts`, upstream's call
//! addresses each element and gathers the references in a
//! `!lit.ref.pack` (`lit.ref.pack.create`), which `VariadicPack.__init__`
//! wraps; the call here builds the pack and the `VariadicPack` over it, a
//! `struct.create` standing for that constructor ([`build_variadic_pack`]).
//!
//! A `read` collector's element is the caller's own place, borrowed, or a
//! value the call binds to a slot of its own; an owned (`var`) list's
//! every element is such a slot, whose value the list then owns: the slot
//! is marked destroyed once the list is built, which tells the lifetime
//! check that neither the caller's normal nor its raise path destroys it
//! again, and the callee's `VariadicList.__deinit__` destroys the element
//! through its pointer. The marks are inputs to that check, which
//! `lower-lit` erases, so a list built below it leaves them out. A
//! `VariadicPack`'s value slot is a temporary the caller destroys after
//! the call, as upstream's caller destroys an rvalue element.

use crate::mir::{FuncRef, MirInstr, MirPlace, Reg};
use mojito_ast::lang_items::LangMethod;
use mojito_hir::hir::VarId;
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{CollectorDecls, ParamDecl, Ty, TyArg, TyKind, variadic_list_type};

/// One element of the list a call builds.
pub enum ListElement {
    /// A place of the caller's the element is, already addressed: `pointer`
    /// is its `ref.make`, typed [`element_lit_ref_type`] for a list and a
    /// pack alike, and `roots` the slots the place lies in, which outlive
    /// the call.
    Borrowed { pointer: Reg, roots: Vec<VarId> },
    /// A value the call holds, bound to a fresh slot of the caller's.
    Value(Reg),
}

/// The declared lists a list's construction is spelled over:
/// `VariadicList`'s, its instance's, and its `@implicit` constructor's
/// whole list, the constructor's application's.
#[derive(Debug, Clone, Copy, Default)]
pub struct ListDecls<'a> {
    pub list: &'a [ParamDecl],
    pub constructor: &'a [ParamDecl],
}

/// The declared lists of the collectors a body binds, `VariadicList`'s and
/// `VariadicPack`'s, which a body's lowering holds while the package
/// declaring them is not yet linked.
#[derive(Debug, Clone, Default)]
pub struct CollectorParams {
    list: Vec<ParamDecl>,
    pack: Vec<ParamDecl>,
}

impl CollectorParams {
    /// The lists `structure` gives the two structs, none for one it does
    /// not declare.
    pub fn of<'a>(structure: impl Fn(&str) -> Option<&'a [ParamDecl]>) -> Self {
        let params = |item: mojito_ast::lang_items::LangItem| {
            structure(item.linked())
                .map(<[ParamDecl]>::to_vec)
                .unwrap_or_default()
        };
        Self {
            list: params(mojito_ast::lang_items::LangItem::VariadicList),
            pack: params(mojito_ast::lang_items::LangItem::VariadicPack),
        }
    }

    /// The lists, borrowed.
    pub fn decls(&self) -> CollectorDecls<'_> {
        CollectorDecls {
            list: &self.list,
            pack: &self.pack,
        }
    }
}

/// The register and slot tables a list's construction extends.
pub trait FrameTables {
    /// A fresh register of type `ty`.
    fn fresh_register(&mut self, ty: Ty) -> Reg;
    /// A fresh slot named `name`, of type `ty`.
    fn fresh_slot(&mut self, name: String, ty: Ty) -> VarId;
    /// Whether the body is lowered MIR, which holds no slot: a value the
    /// construction binds lies in a `pop.stack_allocation` of its own
    /// ([`crate::mir::spill_to_allocation`]).
    fn lowered(&self) -> bool {
        false
    }
}

/// A built list, and what runs around the call passing it.
///
/// `before` runs ahead of the call, `list` is the register the call passes,
/// `ended` marks each slot of an owned list's elements destroyed once the
/// list is built (only [`MirInstr::MarkDestroyed`]s), and `after` follows
/// the call, keeping the borrowed elements, last to first, and the array
/// live through it (only [`MirInstr::KeepAlive`]s). Concrete MIR holds
/// neither kind of marker.
pub struct VariadicListConstruction {
    pub before: Vec<MirInstr>,
    pub list: Reg,
    pub ended: Vec<MirInstr>,
    pub after: Vec<MirInstr>,
}

/// The type of one element reference of a list or pack of `element`s.
///
/// A list gathers it in its `!pop.array`, a pack in its
/// `lit.ref.pack.create`: upstream's
/// `Pointer[element_type, origin]._mlir_lit_ref`, its origin untracked,
/// mutable for an owned list. That origin is the list's or pack's own
/// `origin`, so the list's `_EltPointerType._mlir_lit_ref` is the array's
/// element type, as upstream's constructor argument check fixes it.
pub fn element_lit_ref_type(element: &Ty, owned: bool) -> Ty {
    Ty::lit_ref(RefTy {
        referent: element.clone(),
        origin: element_origin(owned),
        mutability: Mutability::of(owned),
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    })
}

/// The origin of a list's or pack's element references, and so of the
/// collector over them: untracked, mutable for an owned list or a `mut`
/// pack.
pub const fn element_origin(mutable: bool) -> Origin {
    Origin::Untracked { mutable }
}

/// The `VariadicList[element, owned]` over `elements`, in order, its
/// `origin` the element references' ([`element_origin`]), spelled over
/// `decls`.
///
/// It is built as the call builds it ([`VariadicListConstruction`]): the
/// element references' `!pop.array<size, …>`, empty for an empty call, in
/// the `__passed_varargs__` slot, and the list's `@implicit` constructor
/// called on the slot's `!lit.ref`.
///
/// # Panics
///
/// When the elements outnumber an `Int`.
pub fn build_variadic_list(
    tables: &mut impl FrameTables,
    decls: ListDecls<'_>,
    element: &Ty,
    owned: bool,
    elements: Vec<ListElement>,
) -> VariadicListConstruction {
    let reference_ty = element_lit_ref_type(element, owned);
    let origin = element_origin(owned);
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut references = Vec::with_capacity(elements.len());
    let mut ended = Vec::new();
    for value in elements {
        match value {
            ListElement::Borrowed { pointer, roots } => {
                references.push(pointer);
                after.extend(roots.into_iter().map(|var| MirInstr::KeepAlive { var }));
            }
            ListElement::Value(value) => {
                let (reference, slot) = bind_value(
                    tables,
                    format!("$list_element_r{}", value.0),
                    (value, element),
                    reference_ty.clone(),
                    &mut before,
                );
                references.push(reference);
                ended.extend(slot);
            }
        }
    }
    let length = references.len();
    let array_ty: Ty = TyKind::PopArray {
        size: mojito_types::types::ArraySize::Known(
            u64::try_from(length).expect("a call's argument count fits a u64"),
        ),
        element: reference_ty,
    }
    .into();
    let array = tables.fresh_register(array_ty.clone());
    before.push(MirInstr::MakeArray {
        dest: array,
        elems: references,
    });
    let (array_reference, array_slot) = bind_value(
        tables,
        "__passed_varargs__".to_string(),
        (array, &array_ty),
        Ty::lit_ref(RefTy {
            referent: array_ty.clone(),
            origin: Origin::Untracked { mutable: false },
            mutability: Mutability::Immutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        }),
        &mut before,
    );
    let list = tables.fresh_register(variadic_list_type(
        decls.list,
        element.clone(),
        owned,
        owned,
        origin.clone(),
    ));
    before.push(MirInstr::Call {
        dest: list,
        func: FuncRef::named(LangMethod::VariadicListInit.symbol()),
        raises: None,
        args: vec![array_reference],
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        receiver: None,
        // The constructor's whole declared list: the list's binders, its
        // `origin` the element references', then its own `size` and the
        // array's `container_origin`.
        instantiated_args: ParamDecl::apply_named(
            decls.constructor,
            &[
                ("elt_is_mutable", TyArg::value(CtValue::Bool(owned))),
                ("origin", TyArg::origin(origin)),
                ("element_type", TyArg::Ty(element.clone())),
                ("is_owned", TyArg::value(CtValue::Bool(owned))),
                (
                    "size",
                    TyArg::value(CtValue::Index(
                        i64::try_from(length).expect("a call's argument count fits an Int"),
                    )),
                ),
                (
                    "container_origin",
                    TyArg::origin(Origin::Untracked { mutable: false }),
                ),
            ],
        ),
        spread: None,
    });
    let ended = ended
        .into_iter()
        .map(|slot| MirInstr::MarkDestroyed {
            place: MirPlace::root(slot, Some(element.clone())),
        })
        .collect();
    // The borrowed elements die last to first, as the pin destroys a call's
    // argument temporaries.
    after.reverse();
    after.extend(array_slot.map(|var| MirInstr::KeepAlive { var }));
    VariadicListConstruction {
        before,
        list,
        ended,
        after,
    }
}

/// The `VariadicPack` of type `pack_ty` over `elements`, whose types are
/// `element_types`, in order, built as the call builds it.
///
/// The construction ([`VariadicListConstruction`]) is a reference to each
/// element, the `!lit.ref.pack` over them (`lit.ref.pack.create`), mutable
/// for a `mut` collector, and the pack over that. The `!lit.ref.pack`'s
/// origin is [`element_origin`], which `pack_ty` is over too, as upstream's
/// `VariadicPack.__init__` is over its reference pack's.
///
/// What the elements refer to lives through the call: each of the `kept`
/// places (where a borrowed element lies, or the owner a value element was
/// read out of) is referenced again after it, and a value element's slot is
/// kept alive, latest-declared root first, as at any one instruction. The
/// slot of a value among the `shallow` ones, read out of storage its owner
/// keeps, holds no value of its own and is `ended` instead.
pub fn build_variadic_pack(
    tables: &mut impl FrameTables,
    pack_ty: Ty,
    element_types: &[Ty],
    mutable: bool,
    elements: Vec<ListElement>,
    (kept, shallow): (Vec<MirPlace>, Vec<Reg>),
) -> VariadicListConstruction {
    let mut construction = PackConstruction::default();
    let refs = construction.run(tables, element_types, mutable, elements, &shallow);
    construction.finish(tables, pack_ty, refs, kept)
}

/// One segment of a pack a call concatenates
/// ([`build_concatenated_pack`]).
pub enum PackSegment {
    /// A run of plain operands, each with its type.
    Run(Vec<(ListElement, Ty)>),
    /// The `!lit.ref.pack` an unpacked pack holds, already loaded.
    Unpacked(Reg),
}

/// The `VariadicPack` of type `pack_ty` a call concatenates from plain
/// operands and unpacked packs.
///
/// Upstream's `emitConcatenatedPack` builds it so: each run of plain operands the `!lit.ref.pack` of their
/// references (`lit.ref.pack.create`), as [`build_variadic_pack`] makes
/// one, each unpacked pack the `!lit.ref.pack` it holds, their
/// `lit.ref.pack.concat` of type `concatenated` (whose element list is the
/// concatenation of theirs), and the pack over that. `kept` and `shallow`
/// keep the plain operands' referents live as [`build_variadic_pack`]
/// does.
pub fn build_concatenated_pack(
    tables: &mut impl FrameTables,
    (pack_ty, concatenated): (Ty, Ty),
    mutable: bool,
    segments: Vec<PackSegment>,
    (kept, shallow): (Vec<MirPlace>, Vec<Reg>),
) -> VariadicListConstruction {
    let mut construction = PackConstruction::default();
    let packs = segments
        .into_iter()
        .map(|segment| match segment {
            PackSegment::Unpacked(pack) => pack,
            PackSegment::Run(run) => {
                let (elements, types): (Vec<ListElement>, Vec<Ty>) = run.into_iter().unzip();
                construction.run(tables, &types, mutable, elements, &shallow)
            }
        })
        .collect();
    let refs = tables.fresh_register(concatenated);
    construction
        .before
        .push(MirInstr::ConcatRefPack { dest: refs, packs });
    construction.finish(tables, pack_ty, refs, kept)
}

/// Bind `value`, of type `ty`, to fresh storage of the frame, named `name`,
/// and address it by a fresh register of type `reference`, a `!lit.ref` to
/// `ty`, the instructions appended to `before`: a slot's `var.store` and
/// `ref.make`, or in a lowered body ([`FrameTables::lowered`]) the
/// allocation, store, and conversion `lower-memory` makes of them. The
/// reference, and the slot, which a lowered body has none of.
fn bind_value(
    tables: &mut impl FrameTables,
    name: String,
    (value, ty): (Reg, &Ty),
    reference: Ty,
    before: &mut Vec<MirInstr>,
) -> (Reg, Option<VarId>) {
    let pointer = tables.fresh_register(reference);
    if tables.lowered() {
        before.extend(crate::mir::spill_to_allocation(
            value,
            ty,
            pointer,
            &mut |ty| tables.fresh_register(ty),
        ));
        return (pointer, None);
    }
    let slot = tables.fresh_slot(name, ty.clone());
    before.push(MirInstr::DefVar {
        var: slot,
        src: value,
        binding_ty: Some(ty.clone()),
        in_place: false,
    });
    before.push(MirInstr::MakeRef {
        dest: pointer,
        place: MirPlace::root(slot, Some(ty.clone())),
    });
    (pointer, Some(slot))
}

/// The instructions a `VariadicPack`'s construction accumulates: what
/// goes before the call, the slots `ended` once it is built, and the value
/// slots its references address.
#[derive(Default)]
struct PackConstruction {
    before: Vec<MirInstr>,
    ended: Vec<MirInstr>,
    slots: Vec<VarId>,
}

impl PackConstruction {
    /// The `!lit.ref.pack` of references to `elements`, whose types are
    /// `element_types`: a borrowed element's own reference, a value bound
    /// to a slot of its own, whose slot is ended at once when the value is
    /// among the `shallow` ones.
    fn run(
        &mut self,
        tables: &mut impl FrameTables,
        element_types: &[Ty],
        mutable: bool,
        elements: Vec<ListElement>,
        shallow: &[Reg],
    ) -> Reg {
        let mut references = Vec::with_capacity(elements.len());
        for (value, element) in elements.into_iter().zip(element_types) {
            match value {
                ListElement::Borrowed { pointer, .. } => references.push(pointer),
                ListElement::Value(value) => {
                    let (pointer, slot) = bind_value(
                        tables,
                        format!("$pack_element_r{}", value.0),
                        (value, element),
                        element_lit_ref_type(element, mutable),
                        &mut self.before,
                    );
                    references.push(pointer);
                    match slot {
                        Some(slot) if shallow.contains(&value) => {
                            self.ended.push(MirInstr::MarkDestroyed {
                                place: MirPlace::root(slot, Some(element.clone())),
                            });
                        }
                        Some(slot) => self.slots.push(slot),
                        None => {}
                    }
                }
            }
        }
        let refs = tables.fresh_register(
            TyKind::LitRefPack {
                elements: element_types.to_vec(),
                origin: element_origin(mutable),
                mutability: Mutability::of(mutable),
            }
            .into(),
        );
        self.before.push(MirInstr::MakeRefPack {
            dest: refs,
            elems: references,
        });
        refs
    }

    /// The pack of type `pack_ty` over the `!lit.ref.pack` `refs`, and what
    /// keeps its referents live through the call: each `kept` place
    /// referenced again after it, and each value slot kept alive.
    fn finish(
        mut self,
        tables: &mut impl FrameTables,
        pack_ty: Ty,
        refs: Reg,
        kept: Vec<MirPlace>,
    ) -> VariadicListConstruction {
        let pack = tables.fresh_register(pack_ty);
        self.before.push(MirInstr::MakeStruct {
            dest: pack,
            fields: vec![refs],
        });
        // A whole slot is kept alive; a part of one is referenced again, so
        // its other parts die where they are last used.
        let mut lived: Vec<(VarId, Option<MirPlace>)> = kept
            .into_iter()
            .map(|place| {
                let part = !place.proj.is_empty();
                (place.root, part.then_some(place))
            })
            .chain(self.slots.into_iter().map(|slot| (slot, None)))
            .collect();
        lived.sort_by_key(|(var, _)| std::cmp::Reverse(*var));
        lived.dedup_by(|left, right| left.0 == right.0 && left.1.is_none() && right.1.is_none());
        let after = lived
            .into_iter()
            .map(|(var, place)| match place {
                Some(place) => {
                    let referent = place.ty.clone().unwrap_or_else(Ty::none);
                    MirInstr::MakeRef {
                        dest: tables.fresh_register(element_lit_ref_type(&referent, false)),
                        place,
                    }
                }
                None => MirInstr::KeepAlive { var },
            })
            .collect();
        VariadicListConstruction {
            before: self.before,
            list: pack,
            ended: self.ended,
            after,
        }
    }
}
