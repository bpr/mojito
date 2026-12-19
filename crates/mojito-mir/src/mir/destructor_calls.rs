//! Destructor naming: the last step of drop elaboration, upstream's
//! destructor insertion after the lifetime check.
//!
//! Upstream leaves, at each death, a call naming the `__del__` of the dead
//! value's type, in the unwind blocks too. Each `drop.var`, `drop.place`,
//! `drop.reg`, and cleanup-list drop here names that destructor as its `destructor`
//! operand, and the teardown primitives a library body runs name theirs
//! again (`mir::name_teardown_destructors`, which a pass that retypes one
//! reruns), so the symbol walk, the elaborator's respell, and
//! `eliminate-dead-symbols` follow it as they follow a call's callee, and
//! no consumer looks the destructor up from the value's type again. A drop
//! of a type the member table names no `__deinit__` for, a symbolic one
//! included, keeps `None`: the elaborator names an instance's destructor
//! once its type is concrete. Every named drop, decided where drop
//! elaboration placed it, then becomes the call upstream leaves
//! (`mir::lower_drops`), the elaborator doing the same once it has named an
//! instance's. A destructor available only under a `where` clause is
//! called too, as upstream calls `__del__` whatever its clause; the
//! elaborator checks the clause where it instantiates the callee.
//!
//! After an inliner's splice before elaboration, every lifecycle site of
//! the caller is named again ([`name_spliced_lifecycles`]), as the binding
//! may have made one concrete.

use mojito_hir::hir::VarId;

use super::{
    ConsumeJudge, MirBlock, MirDeclarations, MirFunction, MirInstr, forward_trivial_lifecycles,
    instruction_regions_mut, lower_copies_and_moves, lower_drops, lower_pointer_consumes,
    name_constructors, name_teardown_destructors, pass_result_slots,
};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::Ty;
use std::collections::HashMap;

/// Name the destructor of every drop in `function`, regions included, and
/// lower each named drop to the call of its destructor.
pub fn name_destructors(function: &mut MirFunction, declarations: &MirDeclarations) {
    name_in_blocks(
        &mut function.body,
        &function.var_tys,
        &function.reg_types,
        declarations,
    );
    name_teardown_destructors(function, declarations);
    lower_drops(function, &|ty| declarations.register_passable(ty));
}

/// Name the constructor of every copy and move, and the destructor of
/// every drop and storage destroy, of `function` after a splice.
///
/// Each named one is lowered to its call, a storage destroy's as
/// `lower-lit` lowers it ([`lower_pointer_consumes`]); then each copy and
/// move that runs no code in any instance becomes the value itself
/// ([`forward_trivial_lifecycles`]).
///
/// A splice binds a generic callee's parameters, so a lifecycle site of a
/// symbolic type, which named none in the callee, has a concrete type in
/// the caller, as upstream's `inlineGeneratorCall` substitutes the
/// callee's parameter application into the destructor and constructor
/// calls insertion left; naming is a function of the site's type alone.
pub fn name_spliced_lifecycles(function: &mut MirFunction, declarations: &MirDeclarations) {
    name_constructors(function, declarations);
    name_destructors(function, declarations);
    lower_pointer_consumes(
        function,
        &ConsumeJudge {
            register_passable: &|ty| declarations.register_passable(ty),
            runs_no_code: &|ty| declarations.drop_runs_no_code(ty),
            instance: false,
            lowered: function.is_lowered(),
        },
    );
    lower_copies_and_moves(function, &|name| declarations.function(name), true);
    pass_result_slots(function, declarations);
    _ = forward_trivial_lifecycles(function, declarations);
}

fn name_in_blocks(
    block: &mut MirBlock,
    var_tys: &HashMap<VarId, Ty>,
    reg_tys: &HashMap<u32, Ty>,
    declarations: &MirDeclarations,
) {
    let named = |ty: Option<&Ty>| {
        ty.and_then(|ty| declarations.destructor(ty))
            .map(SymbolRef::new)
    };
    for instruction in &mut block.instrs {
        match &mut **instruction {
            MirInstr::DropVar { var, destructor } => *destructor = named(var_tys.get(var)),
            MirInstr::DropPlace { place, destructor } => *destructor = named(place.ty.as_ref()),
            MirInstr::Drop { reg, destructor } => *destructor = named(reg_tys.get(&reg.0)),
            _ => {}
        }
        for region in instruction_regions_mut(instruction) {
            name_in_blocks(region, var_tys, reg_tys, declarations);
        }
    }
}
