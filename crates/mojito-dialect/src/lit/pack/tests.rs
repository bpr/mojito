//! The reference and loan forms: a hand-built MIR body keeping its slots,
//! which MIR's verifier accepts, round-trips with every reference, pack,
//! keep-alive, and loan form, a plain read or write through a place is
//! refused, and each malformed pack op is refused with its diagnostic.

use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_ir::{MirInteriorOrigin, MirLoan, Proj, Reg, UseMode};
use mojito_mir::mir::{MirInstr, MirProgram};
use mojito_types::origin::{Mutability, Origin, OriginSeg, ProjectionOperand, RefTy};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};

use super::{RefPackConcatOp, RefPackCreateOp};
use crate::kgen::call::tests::{first, invalid};
use crate::kgen::constant::ParamConstantOp;
use crate::lit::var::tests::{
    crosses, declaring_nominal, int, module, nominal, place, slotted, use_var,
};
use crate::lit::var::{RefLoadOp, RefStoreOp};
use crate::mojito::slot::RefMakeOp;

/// A reference to `referent`, mutable or not, of the untracked origin.
pub fn reference(referent: Ty, mutable: bool) -> Ty {
    Ty::new(TyKind::Ref(RefTy {
        referent,
        origin: Origin::Untracked { mutable },
        mutability: Mutability::of(mutable),
        address_space: AddressSpaceSlot::GENERIC,
    }))
}

/// Every reference and loan form: a reference made of a whole slot, of a
/// field, and through a reference slot, a read and a write through a
/// reference, two packs and their concatenation, a loan generation with
/// and without interiors, two invalidations, and a keep-alive.
pub fn every_reference_form() -> MirProgram {
    let slots = [
        ("p", nominal()),
        ("x", Ty::int()),
        ("r", reference(Ty::int(), true)),
    ];
    let field = || place(0, &nominal(), vec![(Proj::Field("a".into()), Ty::int())]);
    let whole = || place(1, &Ty::int(), Vec::new());
    let mut through = whole();
    through.through = Some(2);
    let interior = |root, segment| MirInteriorOrigin {
        root,
        path: vec![segment],
    };
    let named = |tag: &str| OriginSeg::Interior(ProjectionOperand::Known(tag.to_string()));
    let pack = |elements: usize| {
        Ty::new(TyKind::LitRefPack {
            elements: vec![Ty::int(); elements],
            origin: Origin::Untracked { mutable: false },
            mutability: Mutability::Immutable,
        })
    };
    let mut program = slotted(
        1,
        &slots,
        &[
            (0, Ty::int()),
            (1, Ty::int()),
            (2, reference(Ty::int(), false)),
            (3, reference(Ty::int(), true)),
            (4, Ty::int()),
            (5, pack(2)),
            (6, pack(1)),
            (7, pack(3)),
            (8, Ty::none()),
            (9, Ty::none()),
            (10, Ty::none()),
            (11, reference(Ty::int(), false)),
        ],
        vec![
            int(1, 1),
            MirInstr::DefVar {
                var: 1,
                src: Reg(1),
                binding_ty: Some(Ty::int()),
                in_place: false,
            },
            MirInstr::MakeRef {
                dest: Reg(2),
                place: whole(),
            },
            MirInstr::MakeRef {
                dest: Reg(3),
                place: field(),
            },
            MirInstr::ReadRef {
                dest: Reg(4),
                reference: Reg(2),
            },
            MirInstr::WriteRef {
                reference: Reg(3),
                value: Reg(4),
            },
            MirInstr::DefVar {
                var: 2,
                src: Reg(3),
                binding_ty: Some(reference(Ty::int(), true)),
                in_place: false,
            },
            MirInstr::MakeRef {
                dest: Reg(11),
                place: through.clone(),
            },
            MirInstr::MakeRefPack {
                dest: Reg(5),
                elems: vec![Reg(2), Reg(11)],
            },
            MirInstr::MakeRefPack {
                dest: Reg(6),
                elems: vec![Reg(2)],
            },
            MirInstr::ConcatRefPack {
                dest: Reg(7),
                packs: vec![Reg(5), Reg(6)],
            },
            MirInstr::EstablishLoans {
                reference: 2,
                loans: vec![
                    MirLoan {
                        place: field(),
                        mutable: true,
                        interior: None,
                        shared: false,
                        setup: false,
                    },
                    MirLoan {
                        place: whole(),
                        mutable: false,
                        interior: Some(interior(1, named("e"))),
                        shared: true,
                        setup: true,
                    },
                    MirLoan {
                        place: through,
                        mutable: false,
                        interior: None,
                        shared: false,
                        setup: false,
                    },
                ],
                marker: Reg(8),
                dest_interior: Some(interior(2, named("d"))),
            },
            MirInstr::InvalidateInteriors {
                base: interior(1, named("e")),
                except: Some(2),
                include_base_generation: true,
                marker: Reg(9),
            },
            MirInstr::InvalidateInteriors {
                base: interior(0, OriginSeg::Subtree),
                except: None,
                include_base_generation: false,
                marker: Reg(10),
            },
            MirInstr::KeepAlive { var: 1 },
            use_var(0, 1, UseMode::Copy),
        ],
    );
    program.functions[0].1.ref_bindings.insert(2);
    program
}

/// `every_reference_form` imported, with `edit` applied to the first op
/// of `T`, given the first constant's value.
pub fn edited<T: Op>(
    edit: impl FnOnce(&Context, Ptr<Operation>, Value),
) -> (Context, pliron::builtin::ops::ModuleOp) {
    let (ctx, module) = module(&every_reference_form());
    let root = module.get_operation();
    let op = first::<T>(&ctx, root).expect("the op");
    let constant = first::<ParamConstantOp>(&ctx, root)
        .expect("a constant")
        .deref(&ctx)
        .get_result(0);
    edit(&ctx, op, constant);
    (ctx, module)
}

#[test]
fn every_reference_and_loan_form_round_trips() {
    assert!(crosses(&declaring_nominal(every_reference_form())) > 0);
}

/// RL3 and RS3: a read or a write carrying no access through a place's
/// reference, which stands for no MIR form.
#[test]
fn a_plain_access_of_a_place_is_refused() {
    let place = |ctx: &Context, op: Ptr<Operation>| {
        first::<RefMakeOp>(ctx, op.deref(ctx).get_parent_op(ctx).unwrap())
            .unwrap()
            .deref(ctx)
            .get_operand(0)
    };
    let (ctx, module) = edited::<RefLoadOp>(|ctx, op, _| {
        let place = place(ctx, op);
        Operation::replace_operand(op, ctx, 0, place);
    });
    invalid(
        &ctx,
        module,
        "`lit.ref_load` carries one `mojito.var_use` or `mojito.place`",
    );
    let (ctx, module) = edited::<RefStoreOp>(|ctx, op, _| {
        let place = place(ctx, op);
        let block = op.deref(ctx).get_parent_block().unwrap();
        let write = block
            .deref(ctx)
            .iter(ctx)
            .find(|store| {
                Operation::is_op::<RefStoreOp>(*store, ctx)
                    && store.deref(ctx).attributes.0.is_empty()
            })
            .unwrap();
        Operation::replace_operand(write, ctx, 1, place);
    });
    invalid(
        &ctx,
        module,
        "`lit.ref_store` carries one `mojito.var_store` or `mojito.place`",
    );
}

/// PC1 and PC2: a pack of no pack type, and one packing a value that is
/// no reference.
#[test]
fn a_malformed_pack_create_is_refused() {
    let (ctx, module) = edited::<RefPackCreateOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 0, constant);
    });
    invalid(
        &ctx,
        module,
        "`lit.ref_pack_create` packs references, and its operand 0 is a",
    );
    let (ctx, module) = edited::<RefPackCreateOp>(|ctx, op, constant| {
        let pack = op.deref(ctx).get_result(0);
        pack.set_type(ctx, constant.get_type(ctx));
    });
    invalid(
        &ctx,
        module,
        "`lit.ref_pack_create` builds a reference pack, not a",
    );
}

/// PK1 to PK3: a concatenation of no operand, and one of a value that is
/// no reference pack.
#[test]
fn a_malformed_pack_concat_is_refused() {
    let (ctx, module) = edited::<RefPackConcatOp>(|ctx, op, _| {
        while op.deref(ctx).get_num_operands() > 0 {
            Operation::remove_operand(op, ctx, 0);
        }
    });
    invalid(&ctx, module, "`lit.ref_pack_concat` has no operand");
    let (ctx, module) = edited::<RefPackConcatOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 1, constant);
    });
    invalid(
        &ctx,
        module,
        "`lit.ref_pack_concat` concatenates reference packs, and its operand 1 is a",
    );
}
