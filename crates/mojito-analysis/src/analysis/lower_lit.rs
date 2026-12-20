//! `lower-lit`: the part of upstream's `LowerLIT` that MIR has, run on
//! each body right after drop elaboration.
//!
//! Upstream's `LITLowerer::lowerLITOps` erases the ownership ops "used
//! internally by the frontend and ownership lowering, but … not needed after
//! that", `lit.ownership.use` among them: a no-op use that keeps a value
//! alive, which is MIR's `lifetime.keep_alive`. Upstream has no op for a
//! loan or for interior invalidation at all, since that state lives inside
//! `CheckLifetimes`; MIR's `loans.establish` and `interiors.invalidate`
//! carry it to the ownership analysis and drop elaboration, which together
//! are MIR's lifetime check, and end here too. A `ref` binding's slot
//! already holds its handle (`ref.make` then `var.store`), as upstream's
//! `lit.ref` value does, so no loan op is left to define it.
//! `ownership.mark_initialized` and `ownership.mark_destroyed` are
//! upstream's `lit.ownership.mark_initialized` and
//! `lit.ownership.mark_destroyed`, which this pass erases too: they told the
//! lifetime check where a value began and where a value or a part ended,
//! and nothing is left to do at run time, since drop elaboration has
//! destroyed each live value statically. `consume.var` is the exit
//! `mark_destroyed` of a `deinit` parameter or pack whose parts drop
//! elaboration destroyed, and goes with them. A call's `deinit` receiver
//! needs no marker, as the call consumes it in place. Below this pass none
//! of the six markers is legal: concrete verification refuses one, and so
//! do both backends.
//!
//! `var.declare` is `lit.var.decl`, which upstream lowers to a stack
//! allocation rather than erasing: the memory lowering below allocates
//! the slot there.
//!
//! `pointer.take` and `pointer.destroy` are upstream's `lit.load.consume`,
//! which `LowerLIT` makes a plain load: this pass lowers each to a
//! `ref.read` through an untracked `!lit.ref`, and a destroy's destructor
//! to its call ([`mojito_mir::mir::lower_pointer_consumes`]), once the
//! ownership analysis and drop elaboration have read them, and again over
//! the destroys the memory lowering writes for a slot's drop. A destroy it
//! cannot call, of an element whose type only an instance decides or of
//! storage whose destroy names nothing, becomes the call of
//! `Deinitable.__deinit__`'s witness, which the elaborator folds per
//! instance. A lowered body holds neither op, which the verifier checks.
//!
//! A `scalar.cast` to `Bool`, the truthiness test of a scalar, is the
//! `@always_inline("builtin")` `__bool__` upstream inlines as it emits the
//! call: this pass writes that body ([`mojito_mir::mir::lower_scalar_truth`]),
//! a compare against zero, a literal's folded constant, or a `Bool` itself.
//! A test of a literal of a symbolic value stays for the elaborator, which
//! lowers it per instance; concrete verification refuses the op.
//!
//! `lit.ref.pack.create` becomes the `struct.create` of its element
//! references, as `LowerLIT` makes it a `kgen.struct.create` of the
//! elements' `!kgen.pointer`s; the register keeps its `!lit.ref.pack` type,
//! the literal struct of those references, and `lit.ref.pack.concat`
//! becomes `kgen.struct.concat` of its operands, keeping its type too, which
//! the elaborator expands once its operands' lengths are bound. A pack's
//! element read is
//! already `struct.extract`, upstream's `kgen.struct.extract`, which MIR
//! lowering emits for `lit.ref.pack.extract` too.
//!
//! Those are the op phase, upstream's `lowerLITOps`
//! ([`mojito_mir::mir::lower_lit_ops`]), whose copy over the dialects is
//! `mojito_dialect::transforms::lower_lit_ops`. The rest of upstream's
//! `LowerLIT`, its type phase (`lowerLITTypes`, [`lower_lit_types`]),
//! lowers memory: each body's slots, places, and references become stack
//! allocations, GEPs, loads, and stores
//! ([`mojito_mir::mir::lower_parametric_functions_memory`]), after the ops
//! above, as upstream's `lowerLITOps` runs before `lowerLITTypes`; its copy
//! over the dialects is `mojito_dialect::transforms::lower_lit_types`,
//! which lowers a body's slots and refuses its places and references so
//! far. So every pass
//! after `lower-lit`, the elaborator, and both backends read lowered
//! memory, at the program seam and at the package seam alike.
//!
//! [`LOWER_MEMORY`] is that lowering over concrete MIR, first in the
//! post-elaboration and mandatory pipelines and again before each backend
//! ([`mojito_mir::mir::lower_memory`]): it lowers the slots the elaborator
//! wrote into an instance and each compile-time application's fragment.
//! An instance's entry registers its concrete types pass otherwise are
//! `lower-arg-conventions`' to rebind, as upstream's `LowerArgConventions`
//! rewrites an instance's arguments (`lowerFuncOp`).

use super::passes::BodiesPass;
pub use mojito_mir::mir::lower_lit_types;
use mojito_mir::mir::{
    MirDeclarations, MirFunction, lower_functions_memory, lower_lit_function_types, lower_lit_ops,
    retire_unnamed_registers,
};

/// The pass, under upstream's name: [`lower_lit`] over a program's bodies.
pub const LOWER_LIT: BodiesPass = BodiesPass {
    name: "lower-lit",
    run: lower_lit,
};

/// `lower-memory` as a named pass, the first of the concrete pipelines.
///
/// It lowers the slots the elaborator wrote into an instance, and passes
/// the result slots a lowered body's calls take
/// ([`lower_functions_memory`]).
pub const LOWER_MEMORY: BodiesPass = BodiesPass {
    name: "lower-memory",
    run: lower_functions_memory,
};

/// Upstream's `LowerLIT` over `functions`, a program's bodies.
///
/// It runs right after drop elaboration: each body's lifetime-only ops are
/// erased and its LIT ops lowered ([`lower_lit_ops`]), then its memory
/// lowered ([`lower_lit_types`]). Returns the index of each body changed,
/// ascending.
pub fn lower_lit(
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
) -> Vec<usize> {
    let mut changed: Vec<usize> = functions
        .iter_mut()
        .enumerate()
        .filter_map(|(at, (_, function))| lower_lit_ops(function, declarations).then_some(at))
        .collect();
    for &at in &changed {
        retire_unnamed_registers(&mut functions[at].1);
    }
    changed.extend(lower_lit_types(functions, declarations));
    changed.sort_unstable();
    changed.dedup();
    changed
}

/// [`lower_lit`] for the one body `function`, named `name`, of an imported
/// package, as the package seam finishes it.
pub fn lower_lit_function(name: &str, function: &mut MirFunction, declarations: &MirDeclarations) {
    lower_lit_ops(function, declarations);
    lower_lit_function_types(name, function, declarations);
}
