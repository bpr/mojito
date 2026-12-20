//! `inline-parametric`: upstream's `InlineParametric`, which its
//! pre-elaboration pipeline runs to open its second round, so that a call
//! to an `@always_inline("nodebug")` or `@always_inline("builtin")`
//! function, or to a plain `@always_inline` function small enough, holds
//! the callee's body instead of naming an instance of it.
//!
//! The callee's body is the one its own run of this pass left
//! ([`Callees::body`]), drops already inserted, so its drops come with it.
//! Every register it brings takes the call's span. Its ops' locations
//! follow MLIR's inliner and the pin's line table ([`inline_locations`]):
//! a plain `@always_inline` or automatic splice stacks the call onto each
//! op's own location, `callsite(op at call)`, so the inlined code keeps
//! the callee's lines inside its frame, and a `nodebug` or `builtin` one
//! puts every op at the call, which is what `nodebug` asks for: the
//! inlined code steps as the call. A `kgen.source_loc`'s own call-site
//! chain follows the same rule ([`extend_source_locations`]).
//! The pin inlines a `nodebug` or `builtin` callee at any size and a plain
//! `@always_inline` one below a size bound ([`INLINE_SIZE_BOUND`] over
//! [`inline_cost`]), and refuses one that reaches a cycle of such calls,
//! lying on it or calling into it.
//!
//! Its splice ([`inline_calls`]) is `automatic-inline`'s too, which admits
//! callees by upstream's `AutomaticInline` rule ([`Admission::Automatic`])
//! over concrete bodies, and binds the mutability parameter a returned
//! reference is spelled at to the call's, and the one a pointer parameter's
//! origin is spelled at to the pointer the call passes or constructs there,
//! through the body's references, pointers, and `!lit.ref`s alike.
//!
//! The splice itself ([`splice`]) binds each entry register of the callee
//! to the call's operand as the call passes its parameter, and places the
//! body in a loop labeled [`LoopLabel::INLINED_CF_SCOPE`], whose returns,
//! and raises when the call has an error edge, break it, as upstream's
//! `inlineGeneratorCall` places it. When the call's error region follows
//! it and leaves by its own raise alone, each raise of the body takes that
//! region in place instead, branching to the handler of the caller's `try`
//! or raising out of the caller from inside the scope, so the scope has
//! one exit and folds away. Such a raise, inlined again at a call whose
//! raises break the scope with the flag, first leaves each nested scope by
//! a flag of its own ([`lift_scoped_raises`]).
//!
//! The call's compile-time arguments replace the callee's binders through
//! every type and parameter site of the body ([`instantiated`]), as
//! upstream substitutes them through MLIR's `AttrTypeReplacer`; an argument
//! over the caller's own binders stays symbolic, for the elaborator to fold
//! in each instance of the caller. A parametric owner's binders take the
//! arguments of the receiver's type, or of the constructed one, its origin
//! binders that type's origins, and `Self` in a body of the owner's own
//! member binds them to themselves; an owner keyed on one type pack
//! (`Tuple[*Ts]`) binds it to that type's element list. A read of a value
//! binder, the owner's (`Self.k`) included, becomes its argument as a
//! constant, upstream's `kgen.param.constant`. A variadic binder binds to
//! its element list, a spread of a type pack to its elements, and a pack
//! the call forwards (`f[*Us]()`) to the caller's own. A callable value
//! binder (`f: def(Int) thin -> Int`) binds to the function the call's
//! register names, as upstream substitutes the parameter value; one whose
//! register names a closure, or nothing, keeps the call. An origin argument
//! binds nothing: the body's origin parameters stay symbolic in the caller
//! as in an instance. A binder's constraints, the callee's `where`
//! clauses, and its availability bind nothing either: the checker judged
//! them at the call, as the pin judges a clause there. An initializer
//! witness call at a bound type binder (`T()`, `Ts[i]()`, `T(copy=x)`) is
//! the bound type's own construction (`mir::construct_type_parameters`),
//! and one the binding leaves open stays the witness call, as upstream's
//! substitution leaves a `kgen.call_param` it cannot fold; a destroy
//! through `Deinitable`'s witness at a type the binding closes is that
//! element's destroy (`mir::fold_destroy_witnesses`). What still
//! keeps the call: a value only the elaborator folds (a deferred or marker
//! value), and a type that still names a bound pack after substitution.
//!
//! After a splice, each copy, move, drop, and storage destroy the binding
//! makes concrete names its constructor or destructor, and is lowered to
//! its call, as upstream's substitution reaches the lifecycle calls drop
//! insertion left.

use super::pre_elaboration::{CallGraphPass, Callees, Cycles};
use mojito_checked::declaration::InlineLevel;
use mojito_common::token::SourceSpan;
use mojito_hir::hir::VarId;
pub use mojito_mir::mir::inline_cost::INLINE_SIZE_BOUND;
use mojito_mir::mir::inline_cost::{COMPTIME_FOR_ITERATIONS, returns_value};
use mojito_mir::mir::instantiation::{
    Arguments, Binding, Instantiation, OwnerInstance, adopt_callee_binders, binding_of,
    fold_parameter_constants, fold_witnesses, forget_spelled_bounds, parameter_constant,
    record_selecting_bounds,
};
use mojito_mir::mir::visit::walk_function_mut;
use mojito_mir::mir::{
    Const, LoopLabel, MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr,
    MirLoc, MirOp, MirPlace, MirTerm, Proj, Raises, Reg, RegionFrame, RegisterTable, Signature,
    construct_type_parameters, defined_registers, for_each_register, fresh_register,
    instruction_regions, instruction_regions_mut, loop_breaks_mut, loop_continues_mut, region_exit,
    with_removed_argument_forwards_erased, without_removed_arguments,
};
use mojito_types::param_expr::ParamExpr;
use mojito_types::types::{Ty, TyKind};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

mod splice;

pub const INLINE_PARAMETRIC: CallGraphPass = CallGraphPass {
    name: "inline-parametric",
    follows: |declaration, _| is_inlined_before_elaboration(declaration),
    cycles: Cycles::Reached,
    reads_bodies: true,
    clones: false,
    erases_dead: false,
    run: inline_parametric,
};

/// Whether upstream's `InlineParametric` reads the body of a function so
/// declared: the calls to one are the edges of the call graph the pass
/// walks.
///
/// It inlines an `@always_inline("nodebug")` or `@always_inline("builtin")`
/// callee before elaboration at any size, and a plain `@always_inline`
/// callee whose body's [`inline_cost`] is below
/// [`INLINE_SIZE_BOUND`].
pub const fn is_inlined_before_elaboration(declaration: &MirFunctionDeclaration) -> bool {
    declaration.inline.is_always_inline()
}

/// The size of `callee`'s finished body as the pin's bound measures it:
/// upstream's `getNumOperations` over the body its nested pipeline
/// cleaned, calibrated against the pin on probe bodies.
///
/// Each operation costs one, an allocation, a GEP, a load, and a store
/// included, and each constant once by its value; a pointer conversion or
/// bitcast is free, as `LowerLIT` makes a reference cast its operand, and
/// so is the creation or field read of a register-passable struct of one
/// field (an `Int`'s `struct.create` from its storage), which upstream's
/// lowering flattens to that field, and so are a `kgen.source_loc` and the
/// field reads of its tuple, which upstream's op gives as three results.
/// Control flow is priced as the structured ops the pin holds before it
/// lowers them: an `if` costs one, and one more per `elif`, a `comptime
/// if` one, each reached `continue` one, and a `try` four beside its
/// parts; each arm of an `if` or `comptime if` costs its terminator. A
/// `comptime for` costs one, and each operation of its body five, as the
/// pin weighs the body it has not yet unrolled. A raising call
/// costs six beyond its call and the `if` on its flag, and one more when
/// its result is read; a `not` two, the `pop.simd.xor` with `true` the
/// pin's `Bool.__invert__` holds; a raise out of the function costs one,
/// and a raising body with none two, for its error result. An escaping
/// variable costs two beyond its allocation for the lifetime markers of
/// each value stored in it, its definition and each reassignment, and
/// a variadic list or pack a call builds what upstream's call lowering
/// and the inlined constructor hold. A call's owned operand costs four
/// beyond its value for the temporary upstream's caller passes it in,
/// three for a memory-only call result, which that call writes in place,
/// and nothing once `elaborated` for a register-passable one, which
/// `LowerArgConventions` passes as the value.
///
/// Before elaboration, a body holding bodies spliced since its last
/// `mem-2-reg` ([`MirFunction::fresh_splices`]) is priced as the pin's
/// `InlineParametric` measures it right after its own splices, before the
/// round's cleanup. A splice of a `None`-returning callee costs one, and
/// so does one carrying a surcharge below; one otherwise leaving an
/// operation costs nothing; one building a register-passable initializer
/// result that is not a `@__transparent_wrapper` costs one, and so does a
/// pure forward of a value (`W(x)`) unless a splice beside it carries a
/// surcharge or leaves a constant; and each copy of a constant the splices
/// left beyond the first costs one. The surcharges: what a callee's own
/// splices cost, which is not their weights but for one per splice of a
/// `None`-returning callee into a callee itself returning `None`; a callee
/// generic over compile-time parameters costs one per binder a value it
/// reads, or a compile-time value an operation carries, names, one per
/// parameter an operation reads, and one for returning such a value it
/// computed; and a value a callee computes and stores through a
/// parameter's address one. A `comptime assert` the splice closed, folded
/// or not, costs one. A variable whose address only a splice took and
/// dropped costs nothing, as the pin's uncleaned body holds none, and
/// neither does a register-passable initializer result a splice built,
/// nor its loads and stores, as upstream builds it as the value its
/// initializer returns.
///
/// Before elaboration, whether cleaned or not, a body returning a value
/// costs one less, and a `comptime assert` whose condition still names a
/// parameter one, which elaboration alone resolves: at the pin `return x`
/// costs one less than `pass`, a body of splices one less than its
/// `None`-returning twin, and a generic `M[k]` asserting `k < 3` and `k <
/// 4` one more than asserting `k < 3` alone, at either round.
///
/// `signature` is `callee`'s.
pub fn inline_cost(
    callee: &MirFunction,
    signature: Signature,
    declarations: &MirDeclarations,
    elaborated: bool,
) -> usize {
    splice::inline_cost(callee, signature, declarations, elaborated)
}

/// Inline into `function` every call [`Callees::body`] answers whose shape
/// this pass inlines, in its `try` regions too; returns whether it inlined
/// one.
pub fn inline_parametric(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    callees: &Callees<'_>,
) -> bool {
    inline_calls(name, function, declarations, callees, Admission::Parametric)
}

/// Which callees a call graph pass splicing bodies inlines, of those its
/// [`Callees`] answers a body for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// `InlineParametric`'s: a plain `@always_inline` callee only below
    /// [`INLINE_SIZE_BOUND`].
    Parametric,
    /// `AutomaticInline`'s (`shouldInlineCallee`): an always-inline callee
    /// at any size, and an undecorated one whose [`inline_cost`] is below
    /// `bound`, the threshold its optimization level gives
    /// ([`automatic_inline_threshold`]); never a `@no_inline` one. At
    /// threshold 0, upstream's `-O0`, it admits the always-inline callees
    /// alone.
    ///
    /// [`automatic_inline_threshold`]: mojito_mir::mir::inline_cost::automatic_inline_threshold
    Automatic { bound: usize },
}

impl Admission {
    /// Whether the pass admitting callees so runs after elaboration, over
    /// concrete bodies only: `AutomaticInline`'s, whose callees are
    /// instances with nothing left to bind.
    pub const fn after_elaboration(self) -> bool {
        matches!(self, Self::Automatic { .. })
    }

    /// Whether a call to `callee`, so declared, is inlined.
    fn admits(
        self,
        declaration: &MirFunctionDeclaration,
        callee: &MirFunction,
        declarations: &MirDeclarations,
    ) -> bool {
        let signature = Signature::of(Some(declaration));
        match (self, declaration.inline) {
            (_, InlineLevel::Never) => false,
            (Self::Parametric, InlineLevel::Always) => {
                inline_cost(callee, signature, declarations, false) < INLINE_SIZE_BOUND
            }
            (Self::Automatic { bound }, InlineLevel::Automatic) => {
                bound > 0 && inline_cost(callee, signature, declarations, true) < bound
            }
            _ => true,
        }
    }
}

/// Inline into `function` every call [`Callees::body`] answers whose
/// callee `admission` admits and whose shape the splice handles, in its
/// `try` regions too; returns whether it inlined one. Each single-exit
/// scope a splice leaves is folded into its caller at once, as upstream's
/// inliners fold each `inlineRegion` reports single-exit
/// (`foldTrivialLoop`), so the pipeline's next `canonicalize` folds a
/// value the callee built and the caller takes apart.
pub fn inline_calls(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    callees: &Callees<'_>,
    admission: Admission,
) -> bool {
    let changed = splice::inline_calls(name, function, declarations, callees, admission);
    if changed {
        // Upstream's `AutomaticInline` splices a concrete callee as it is:
        // its methods called directly, and its lifecycles named. The calls
        // come first, so the copy reading a reference result is a
        // lifecycle site like any other.
        if !admission.after_elaboration() {
            mojito_mir::mir::call_resolved_methods(function, declarations);
            mojito_mir::mir::name_spliced_lifecycles(function, declarations);
        }
        super::simplify_cf::fold_inlined_scopes(function);
    }
    changed
}

/// What an inlined call returns through.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Returned {
    /// Nothing: the callee returns `None`.
    None,
    /// The wrapper loop's result, which each `break` carries, as
    /// upstream's `hlcf.break` does: the call's register is that result,
    /// with no move initializer.
    Value,
    /// A constructor's `out self` slot, which the call's register takes
    /// forwarded.
    Out,
}

/// Extend the call-site chain of every `kgen.source_loc` of `block`, a
/// body inlined at a call located at `call`, as MLIR's inliner relocates
/// an inlined op: an `@always_inline` callee's sites gain the call as
/// their next frame out, `callsite(op at call)`, and a `nodebug` or
/// `builtin` callee's take the call's own location, so the inlined code
/// reports as the call.
fn extend_source_locations(block: &mut MirBlock, inline: InlineLevel, call: Option<&SourceSpan>) {
    let Some(call) = call else {
        return;
    };
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            extend_source_locations(region, inline, Some(call));
        }
        if let MirInstr::SourceLoc { location, .. } = &mut **instruction {
            match inline {
                InlineLevel::NoDebug | InlineLevel::Builtin => *location = vec![call.clone()],
                InlineLevel::Always | InlineLevel::Automatic | InlineLevel::Never => {
                    location.push(call.clone());
                }
            }
        }
    }
}

/// Place `blocks`, an inlined body, as upstream's `inlineGeneratorCall`
/// places every one: in a loop labeled [`LoopLabel::INLINED_CF_SCOPE`]
/// appended to `caller`, the call's block, whose every return, and every
/// raise when the call has a raise edge, at any depth, breaks that loop as
/// `exit` rewrites it, or, for a raise, ends in the call's error region
/// when `exit` places it there; `resumed` follows the loop, which is at
/// the call's location. Returns the loop's position.
fn splice_region(
    function: &mut MirFunction,
    caller: &mut MirBlock,
    (mut blocks, loc): (MirBlock, Option<&MirLoc>),
    resumed: Vec<MirOp>,
    mut exit: ReturnExit,
) -> usize {
    if exit.breaks_raises() {
        let span = exit.span(function);
        lift_scoped_raises(function, &mut blocks, span.as_ref());
    }
    exit.break_returns(function, &mut blocks);
    let at = caller.instrs.len();
    caller.instrs.push(MirOp::located(
        MirInstr::Loop {
            label: Some(LoopLabel::INLINED_CF_SCOPE),
            operands: Vec::new(),
            args: Vec::new(),
            results: exit.results(),
            body: Box::new(blocks),
        },
        loc,
    ));
    caller.instrs.extend(resumed);
    at
}

/// How an inlined body's returns leave it: through what it returns, and
/// `dest`, the call's register, which a [`Returned::Value`] makes the
/// wrapper loop's result, and how its raises do when the call has a raise
/// edge.
struct ReturnExit {
    result: Returned,
    dest: Reg,
    /// The call's raise edge, whose flag the wrapper loop's results
    /// define after the call's register, as upstream's inlined
    /// `lit.error_return` returns the error flag: a return breaks with the
    /// flag false, a `raise` with it true, its error in the edge's slot the
    /// callee's error slot is bound to, and the call's error region after
    /// the loop destroys what the caller holds.
    raises: Option<Raises>,
    /// The call's error region when each raise of the body takes it in
    /// place of the break carrying the flag: a raise then leaves the scope
    /// for the region's own exit, the handler of the `try` enclosing the
    /// call or the caller's raise, and the loop carries no flag.
    error_region: Option<PlacedRegion>,
}

/// A call's error region an inlined body's raises take in place
/// ([`ReturnExit::error_region`]): the first raise takes it as it is, and
/// each later one a copy whose every defined register is fresh.
struct PlacedRegion {
    block: MirBlock,
    placed: bool,
}

impl PlacedRegion {
    const fn new(block: MirBlock) -> Self {
        Self {
            block,
            placed: false,
        }
    }

    /// The region for the next raise of the body, as `IRMapping` maps a
    /// cloned op's results.
    fn next(&mut self, function: &mut MirFunction) -> MirBlock {
        let mut copy = self.block.clone();
        if std::mem::replace(&mut self.placed, true) {
            let mut defined = Vec::new();
            defined_registers(&copy, &mut defined);
            let mut renamed = HashMap::new();
            for register in defined {
                renamed.entry(register.0).or_insert_with(|| {
                    let ty = function
                        .reg_types
                        .get(&register.0)
                        .cloned()
                        .unwrap_or_else(Ty::none);
                    let span = function
                        .spans
                        .0
                        .get(&register.0)
                        .map(|(span, _)| span.clone());
                    fresh_register(function, ty, span.as_ref())
                });
            }
            for_each_register(&mut copy, &mut |register| {
                if let Some(&fresh) = renamed.get(&register.0) {
                    *register = fresh;
                }
            });
        }
        copy
    }
}

impl ReturnExit {
    /// Whether a raise of the body breaks the wrapper loop with the raise
    /// edge's flag, rather than taking the call's error region in place
    /// or leaving the body as it left the callee.
    const fn breaks_raises(&self) -> bool {
        self.raises.is_some() && self.error_region.is_none()
    }

    /// The span of the call's register, which each value the rewrite
    /// defines takes.
    fn span(&self, function: &MirFunction) -> Option<SourceSpan> {
        function
            .spans
            .0
            .get(&self.dest.0)
            .map(|(span, _)| span.clone())
    }

    /// The wrapper loop's results: the call's register when the body
    /// returns a value, then the raise edge's flag unless the body's
    /// raises take the error region in place.
    fn results(&self) -> Vec<Reg> {
        let mut results = if self.result == Returned::Value {
            vec![self.dest]
        } else {
            Vec::new()
        };
        if let Some(raises) = &self.raises
            && self.error_region.is_none()
        {
            results.push(raises.flag);
        }
        results
    }

    /// Rewrite a return ending `block` into a break of the wrapper loop,
    /// carrying the returned value when the loop has a result. A
    /// value-less return from a function returning a value is the
    /// checker's unreachable fall-off; a break carrying no value cannot
    /// leave a loop with a result, so it is unreachable there. A raise out
    /// of the callee (`lit.error_return`) breaks the loop too when the call
    /// has a raise edge, and leaves the body as it left the callee when it
    /// has none, either way through the slot the callee's error slot is
    /// bound to; a raise naming a `try` of the callee stays. A raise that
    /// takes the call's error region in place ends in that region's exit
    /// instead. A value the path does not define is upstream's
    /// `#interp.uninitmem`.
    fn rewrite(&mut self, function: &mut MirFunction, block: &mut MirBlock) {
        if matches!(block.term, MirTerm::ErrorReturn)
            && let Some(region) = &mut self.error_region
        {
            let mut region = region.next(function);
            block.instrs.append(&mut region.instrs);
            block.term = region.term;
            return;
        }
        let span = self.span(function);
        let constant = |function: &mut MirFunction, block: &mut MirBlock, ty: Ty, k| {
            let dest = fresh_register(function, ty, span.as_ref());
            let loc = span.clone().map(MirLoc::from);
            block
                .instrs
                .push(MirOp::located(MirInstr::Const { dest, k }, loc.as_ref()));
            dest
        };
        let raised = matches!(block.term, MirTerm::ErrorReturn);
        let mut values = match &block.term {
            MirTerm::Return(Some(value)) if self.result == Returned::Value => vec![*value],
            MirTerm::Return(_) if matches!(self.result, Returned::None | Returned::Out) => {
                Vec::new()
            }
            MirTerm::Return(_) => {
                block.term = MirTerm::Unreachable;
                return;
            }
            MirTerm::ErrorReturn if self.raises.is_some() => {
                if self.result == Returned::Value {
                    let ty = function
                        .reg_types
                        .get(&self.dest.0)
                        .cloned()
                        .unwrap_or_else(Ty::none);
                    vec![constant(function, block, ty, Const::UninitMem)]
                } else {
                    Vec::new()
                }
            }
            _ => return,
        };
        if self.raises.is_some() && self.error_region.is_none() {
            values.push(constant(function, block, Ty::bool(), Const::Bool(raised)));
        }
        block.term = MirTerm::Break {
            label: Some(LoopLabel::INLINED_CF_SCOPE),
            values,
        };
    }

    /// [`Self::rewrite`] every return, and every raise, of `blocks` and
    /// their regions into a break of the [`LoopLabel::INLINED_CF_SCOPE`]
    /// loop, upstream's `hlcf.break` of `inlined_cf_scope`.
    fn break_returns(&mut self, function: &mut MirFunction, block: &mut MirBlock) {
        for region in block
            .instrs
            .iter_mut()
            .flat_map(|op| instruction_regions_mut(op))
        {
            self.break_returns(function, region);
        }
        self.rewrite(function, block);
    }
}

/// Lift each raise (`lit.error_return`) a [`LoopLabel::INLINED_CF_SCOPE`]
/// loop of `block` holds, at any depth, out of that loop, for a splice
/// whose raises break its own wrapper loop: a break of the wrapper from
/// inside a nested one would leave the nearer loop, which carries the same
/// label. Such a raise is one an earlier splice placed from its call's
/// error region, the only exit an inlined scope keeps.
///
/// The nested loop takes a flag result, as a splice that breaks its raises
/// carries one: each break of it carries `false`, and each raise becomes
/// a break carrying an uninitialized value for each other result and
/// `true`, these constants opening the loop's body, each new value
/// spanning `span` and each constant located there. An `if` on the flag,
/// at the loop's location, raises after it, where the splice's rewrite
/// finds it. Inner loops go first, so a raise leaves each
/// scope between it and the splice's.
fn lift_scoped_raises(function: &mut MirFunction, block: &mut MirBlock, span: Option<&SourceSpan>) {
    let mut at = 0;
    while at < block.instrs.len() {
        let op = &mut block.instrs[at];
        for region in instruction_regions_mut(op) {
            lift_scoped_raises(function, region, span);
        }
        at += 1;
        let loc = op.loc.clone();
        let MirInstr::Loop {
            label: Some(LoopLabel::INLINED_CF_SCOPE),
            results,
            body,
            ..
        } = &mut op.instr
        else {
            continue;
        };
        if !holds_raise(body) {
            continue;
        }
        let flag = fresh_register(function, Ty::bool(), span);
        let mut opening = Vec::new();
        let at_span = span.cloned().map(MirLoc::from);
        let mut constant = |function: &mut MirFunction, ty: Ty, k: Const| {
            let dest = fresh_register(function, ty, span);
            opening.push(MirOp::located(
                MirInstr::Const { dest, k },
                at_span.as_ref(),
            ));
            dest
        };
        let normal = constant(function, Ty::bool(), Const::Bool(false));
        let mut raised: Vec<Reg> = results
            .iter()
            .map(|result| {
                let ty = function
                    .reg_types
                    .get(&result.0)
                    .cloned()
                    .unwrap_or_else(Ty::none);
                constant(function, ty, Const::UninitMem)
            })
            .collect();
        raised.push(constant(function, Ty::bool(), Const::Bool(true)));
        loop_breaks_mut(body, Some(LoopLabel::INLINED_CF_SCOPE), &mut |values, _| {
            values.push(normal);
        });
        break_raises(body, &raised);
        body.instrs.splice(0..0, opening);
        results.push(flag);
        let raise = MirInstr::If {
            results: Vec::new(),
            cond: flag,
            then: Box::new(MirBlock {
                instrs: Vec::new(),
                term: MirTerm::ErrorReturn,
            }),
            elifs: Vec::new(),
            else_args: Vec::new(),
            orelse: Box::new(MirBlock {
                instrs: Vec::new(),
                term: MirTerm::Yield(Vec::new()),
            }),
        };
        block.instrs.insert(at, MirOp::located(raise, loc.as_ref()));
        at += 1;
    }
}

/// Whether `block` or one of its regions ends in a raise.
fn holds_raise(block: &MirBlock) -> bool {
    matches!(block.term, MirTerm::ErrorReturn)
        || block
            .instrs
            .iter()
            .flat_map(|op| instruction_regions(op))
            .any(holds_raise)
}

/// End each raise of `block` and its regions in a break of the
/// [`LoopLabel::INLINED_CF_SCOPE`] loop carrying `values`.
fn break_raises(block: &mut MirBlock, values: &[Reg]) {
    for region in block
        .instrs
        .iter_mut()
        .flat_map(|op| instruction_regions_mut(op))
    {
        break_raises(region, values);
    }
    if matches!(block.term, MirTerm::ErrorReturn) {
        block.term = MirTerm::Break {
            label: Some(LoopLabel::INLINED_CF_SCOPE),
            values: values.to_vec(),
        };
    }
}

/// Add to `function`'s `callee_removed_params` each callee a call names
/// that it has no entry for, by the removals of the callee's body: the
/// copy or move constructor a copy or move of an inlined body's slot calls
/// once named and lowered, which no inlined callee's snapshot listed, so
/// the verifier reads the call at the constructor's kept parameters as the
/// call-graph pass will.
fn record_lowered_callees(function: &mut MirFunction, callees: &Callees<'_>) {
    let mut named = Vec::new();
    call_targets_in(&function.body, &mut named);
    for callee in named {
        if function
            .callee_removed_params
            .binary_search_by(|(name, _)| name.as_str().cmp(&callee))
            .is_ok()
        {
            continue;
        }
        if let Some((_, params)) = callees.unit_removals(&callee) {
            merge_callee_removals(
                &mut function.callee_removed_params,
                &[(callee, params.to_vec())],
            );
        }
    }
}

/// The callees the direct calls of `block` and their regions name.
fn call_targets_in(block: &MirBlock, out: &mut Vec<String>) {
    for instruction in &block.instrs {
        if let MirInstr::Call { func, .. } = &**instruction {
            out.push(func.0.to_string());
        }
        for region in instruction_regions(instruction) {
            call_targets_in(region, out);
        }
    }
}

/// The generator of `full`, so declared, without its `removed`
/// arguments: the body a direct call inlines, in either form. Its own
/// forwards to its callees' removed arguments went before its arguments
/// were judged, so it is read through the view the elaborator reads an
/// instance through, the forwards erased and the operands kept for the
/// elaborator to drop at each call.
fn reduced_generator(
    full: &MirFunction,
    full_declaration: &MirFunctionDeclaration,
    removed: &[VarId],
    declarations: &MirDeclarations,
) -> (MirFunction, MirFunctionDeclaration) {
    let forwards = with_removed_argument_forwards_erased(
        &full_declaration.lowered_name,
        full,
        declarations,
        &|callee| {
            full.callee_removed_args
                .iter()
                .find(|(discounted, _)| discounted == callee)
                .map(|(_, slots)| slots.as_slice())
        },
    );
    let source = forwards.as_ref().map_or(full, |(view, _)| view);
    without_removed_arguments(source, full_declaration, removed)
}

/// Add to a caller's `callee_removed_params` an inlined callee's: the
/// inlined body forwards to the callee's callees as the callee did, by
/// their removals then.
fn merge_callee_removals(
    into: &mut Vec<(String, Vec<mojito_types::param_expr::ParamId>)>,
    from: &[(String, Vec<mojito_types::param_expr::ParamId>)],
) {
    for (callee, ids) in from {
        match into.binary_search_by(|(name, _)| name.as_str().cmp(callee)) {
            Ok(at) => {
                let held = &mut into[at].1;
                held.extend(ids.iter().cloned());
                held.sort_by_key(|id| id.slot);
                held.dedup();
            }
            Err(at) => into.insert(at, (callee.clone(), ids.clone())),
        }
    }
}

/// Add to `made` the place each reference `blocks` and their regions make
/// refers to, by its register, and to `returned` each register they return.
fn references_and_returns<'b>(
    block: &'b MirBlock,
    made: &mut HashMap<u32, &'b MirPlace>,
    returned: &mut Vec<Reg>,
) {
    for instruction in &block.instrs {
        if let MirInstr::MakeRef { dest, place } = &**instruction {
            made.insert(dest.0, place);
        }
        for region in instruction_regions(instruction) {
            references_and_returns(region, made, returned);
        }
    }
    if let MirTerm::Return(Some(value)) = block.term {
        returned.push(value);
    }
}

/// Add to `returned` each value a region result it holds merges, at any
/// depth: what a `break` of `block` carries for a loop result, each
/// operand and `continue` value defining a loop argument, what each arm
/// of an `if` yields for its result, and both cases of a `pop.select`, the
/// merges a structured body's returns lower to. Outer regions go first, so a nested region's result
/// an outer one merges brings its own values. Returns the region results
/// and arguments so expanded.
fn carried_values(block: &mut MirBlock, returned: &mut Vec<Reg>) -> HashSet<u32> {
    let mut merged = HashSet::new();
    for instruction in &mut block.instrs {
        match &mut **instruction {
            MirInstr::Loop {
                label,
                operands,
                args,
                results,
                body,
            } => {
                for (at, result) in results.iter().enumerate() {
                    if returned.contains(result) {
                        merged.insert(result.0);
                        loop_breaks_mut(body, *label, &mut |values, _| {
                            returned.extend(values.get(at));
                        });
                    }
                }
                for (at, arg) in args.iter().enumerate() {
                    if returned.contains(arg) {
                        merged.insert(arg.0);
                        returned.extend(operands.get(at));
                        loop_continues_mut(body, *label, &mut |values, _| {
                            returned.extend(values.get(at));
                        });
                    }
                }
            }
            MirInstr::If {
                results,
                then,
                elifs,
                orelse,
                ..
            } => {
                for (at, result) in results.iter().enumerate() {
                    if returned.contains(result) {
                        merged.insert(result.0);
                        let arms = std::iter::once(&**then)
                            .chain(elifs.iter().map(|elif| &elif.then))
                            .chain(std::iter::once(&**orelse));
                        for arm in arms {
                            if let MirTerm::Yield(values) = &arm.term {
                                returned.extend(values.get(at));
                            }
                        }
                    }
                }
            }
            MirInstr::Select {
                dest,
                on_true,
                on_false,
                ..
            } if returned.contains(dest) => {
                merged.insert(dest.0);
                returned.extend([*on_true, *on_false]);
            }
            _ => {}
        }
        for region in instruction_regions_mut(instruction) {
            merged.extend(carried_values(region, returned));
        }
    }
    merged
}

/// Give each call of `block`, at any depth, that defines one of
/// `returned` the reference type `ty` as its result: a subscript's selected
/// result and a call's reference result, which name the reference the
/// register holds.
fn retype_reference_results(block: &mut MirBlock, returned: &[Reg], ty: &Ty) {
    let TyKind::Ref(reference) = ty.kind() else {
        return;
    };
    for instruction in &mut block.instrs {
        match &mut **instruction {
            MirInstr::Index {
                dest,
                call: Some(call),
                ..
            } if returned.contains(dest) => {
                call.result_ty = ty.clone();
                if call.reference_result.is_some() {
                    call.reference_result = Some(reference.clone());
                }
            }
            MirInstr::MethodCall {
                dest,
                reference_result: Some(result),
                ..
            }
            | MirInstr::CallParam {
                dest,
                reference_result: Some(result),
                ..
            } if returned.contains(dest) => **result = reference.clone(),
            _ => {}
        }
        for region in instruction_regions_mut(instruction) {
            retype_reference_results(region, returned, ty);
        }
    }
}

/// How many `continue`s of `block`, a structured body, a loop's or a
/// `comptime for`'s, are reached, each the back edge lowering makes of it,
/// one inside a `comptime for` counted [`COMPTIME_FOR_ITERATIONS`] times
/// per enclosing one.
fn structured_back_edges(block: &MirBlock) -> usize {
    let mut walk = ContinueWalk {
        frames: Vec::new(),
        weight: 1,
        back_edges: 0,
    };
    walk.region(block);
    walk.back_edges
}

/// The walk [`structured_back_edges`] counts with: the frames enclosing
/// the region being walked, innermost last, each beside whether a reached
/// terminator leaves it and whether one resumes it, and how many times
/// they count an operation of that region.
struct ContinueWalk {
    frames: Vec<(RegionFrame, bool, bool)>,
    weight: usize,
    back_edges: usize,
}

impl ContinueWalk {
    /// Walk `block`, a reached region's; returns whether its `yield` or
    /// elif condition's end is reached. A block's end is reached when each
    /// region op before it completes.
    fn region(&mut self, block: &MirBlock) -> bool {
        if !block
            .instrs
            .iter()
            .all(|instruction| self.completes(instruction))
        {
            return false;
        }
        if let Some((target, resume)) = region_exit(&block.term) {
            if resume && matches!(target, RegionFrame::Loop(_) | RegionFrame::ComptimeFor) {
                self.back_edges += self.weight;
            }
            if let Some((_, left, resumed)) = self
                .frames
                .iter_mut()
                .rev()
                .find(|(kind, ..)| target.names(*kind))
            {
                *if resume { resumed } else { left } = true;
            }
        }
        matches!(
            block.term,
            MirTerm::Yield(_) | MirTerm::ComptimeYield(_) | MirTerm::ElifCond { .. }
        )
    }

    /// Walk the reached `instruction`'s regions; returns whether control
    /// continues after it. An `if` or `comptime if` completes when a
    /// reached arm yields, a loop when a reached `break` leaves it, and a
    /// `match` when a reached case completes or its else region yields, a
    /// case reached when the one before it reaches `match.next`.
    fn completes(&mut self, instruction: &MirInstr) -> bool {
        match instruction {
            MirInstr::If {
                then,
                elifs,
                orelse,
                ..
            } => {
                let mut completes = self.region(then);
                let mut rest = true;
                for elif in elifs {
                    rest = rest && self.region(&elif.cond);
                    completes |= rest && self.region(&elif.then);
                }
                (rest && self.region(orelse)) | completes
            }
            MirInstr::ComptimeIf { arms, orelse, .. } => arms
                .iter()
                .chain(std::iter::once(&**orelse))
                .fold(false, |completes, arm| self.region(arm) | completes),
            MirInstr::Loop { label, body, .. } => self.framed(RegionFrame::Loop(*label), body).0,
            MirInstr::ComptimeFor { body, .. } => self.framed(RegionFrame::ComptimeFor, body).0,
            MirInstr::Match { cases, orelse, .. } => {
                let mut completes = false;
                for case in cases {
                    let (completed, next) = self.framed(RegionFrame::MatchCase, &case.body);
                    completes |= completed;
                    if !next {
                        return completes;
                    }
                }
                self.region(orelse) | completes
            }
            _ => true,
        }
    }

    /// Walk `block` under a fresh frame of `kind`; returns whether a
    /// reached terminator leaves it and whether one resumes it.
    fn framed(&mut self, kind: RegionFrame, block: &MirBlock) -> (bool, bool) {
        let weight = self.weight;
        if kind == RegionFrame::ComptimeFor {
            self.weight *= COMPTIME_FOR_ITERATIONS;
        }
        self.frames.push((kind, false, false));
        self.region(block);
        self.weight = weight;
        self.frames
            .pop()
            .map_or((false, false), |(_, left, resumed)| (left, resumed))
    }
}

/// What a callee of `signature` returns through: nothing when it returns
/// `None` by value, else the wrapper loop's result, a reference to a `None`
/// among them.
fn result_of(signature: Signature) -> Returned {
    if returns_value(signature) {
        Returned::Value
    } else {
        Returned::None
    }
}

/// `callee`, so declared, with its own compile-time parameters bound to
/// the call's `arguments`, and its `owner`'s to the owner's type, beside
/// the instance's declaration: its regular parameters, result, and error
/// type bound alike, as upstream's instance generator binds its function
/// type, its receiver and collectors typed by the instance's entry
/// registers. The callee itself when it declares none and has no
/// parametric owner, `None` when the binding keeps the call.
fn instantiated<'c, 'd>(
    callee: &'c MirFunction,
    declaration: &'d MirFunctionDeclaration,
    owner: Option<&OwnerInstance<'_>>,
    arguments: &Arguments<'_>,
    (declarations, caller): (&MirDeclarations, &str),
) -> Option<(Cow<'c, MirFunction>, Cow<'d, MirFunctionDeclaration>)> {
    match binding_of(declaration, owner, arguments) {
        Binding::Nothing => return Some((Cow::Borrowed(callee), Cow::Borrowed(declaration))),
        Binding::Kept => return None,
        Binding::Parameters => {}
    }
    let mut instantiation =
        Instantiation::new(declaration, owner, arguments, (declarations, caller))?;
    let instance = instantiation.declaration(declaration)?;
    let mut function = callee.clone();
    record_selecting_bounds(&mut function.body, &function.reg_types, declarations);
    // A body's `Pointer[mut=m, T, o.unsafe_mut_cast[m]()]` registers take
    // the binder's mutability, as the call's own result type does: an
    // argument over the caller's binders leaves `m` symbolic, and a
    // pointer's `mut` names no value parameter.
    for ty in function.reg_types.values_mut() {
        *ty = mojito_types::types::settle_symbolic_cast_pointers(ty);
    }
    walk_function_mut(&mut instantiation, &mut function).ok()?;
    construct_type_parameters(
        &mut function.body,
        &instantiation,
        declarations,
        &mut RegisterTable {
            n_regs: &mut function.n_regs,
            reg_types: &mut function.reg_types,
            lowered: true,
        },
    )
    .ok()?;
    // A destroy through `Deinitable`'s witness at a type the binding
    // closes is the destroy of its element, which the splice names.
    mojito_mir::mir::fold_destroy_witnesses(&mut function, &|ty| {
        !mojito_types::types::is_symbolic(ty)
    });
    if !instantiation.members().is_empty() {
        read_members(
            &mut function.body,
            instantiation.members(),
            &function.reg_types,
        );
    }
    fold_parameter_constants(&mut function.body, &function.reg_types);
    let mut blocks = std::mem::take(&mut function.body);
    fold_witnesses(&mut blocks, &function, declarations);
    forget_spelled_bounds(&mut blocks, &function.reg_types, declarations);
    adopt_callee_binders(&mut blocks, &function.reg_types);
    function.body = blocks;
    Some((Cow::Owned(function), Cow::Owned(instance)))
}

/// Rewrite each read of an owner value binder through the receiver, slot
/// 0, in `blocks`, its regions included, into the binder's argument as a
/// constant typed by the read's register, where the argument is closed
/// enough to select what the read projects.
fn read_members(
    block: &mut MirBlock,
    members: &[(String, ParamExpr)],
    reg_types: &std::collections::HashMap<u32, Ty>,
) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            read_members(region, members, reg_types);
        }
        let MirInstr::LoadPlace { dest, place } = &mut **instruction else {
            continue;
        };
        if place.root != 0 || place.through.is_some() {
            continue;
        }
        let storage = place.storage();
        let Some((Proj::Field(field), projected)) = storage.proj.split_first() else {
            continue;
        };
        let Some((_, value)) = members.iter().find(|(name, _)| name == field) else {
            continue;
        };
        let ty = reg_types.get(&dest.0);
        let k = if projected.is_empty() {
            Some(parameter_constant(value, ty))
        } else {
            value
                .as_constant()
                .and_then(|value| Const::of_projected_parameter_value(value, projected, ty))
        };
        if let Some(k) = k {
            **instruction = MirInstr::Const { dest: *dest, k };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(instrs: Vec<MirInstr>, term: MirTerm) -> MirBlock {
        MirBlock {
            instrs: mojito_mir::mir::unlocated(instrs),
            term,
        }
    }

    fn body(blocks: MirBlock) -> MirFunction {
        MirFunction {
            body: blocks,
            n_regs: 1,
            reg_types: HashMap::from([(0, Ty::bool())]),
            ..MirFunction::default()
        }
    }

    /// A structured body prices each loop its `continue`s resume as one
    /// back edge, as upstream prices `hlcf` directly.
    #[test]
    fn structured_back_edges_count_resumed_loops() {
        let raising_body = one(
            vec![MirInstr::Loop {
                label: Some(LoopLabel(0)),
                operands: Vec::new(),
                args: Vec::new(),
                results: Vec::new(),
                body: Box::new(one(Vec::new(), MirTerm::ErrorReturn)),
            }],
            MirTerm::Unreachable,
        );
        let breaking_if = MirInstr::If {
            results: Vec::new(),
            cond: Reg(0),
            then: Box::new(one(
                Vec::new(),
                MirTerm::Break {
                    label: Some(LoopLabel(0)),
                    values: Vec::new(),
                },
            )),
            else_args: Vec::new(),
            elifs: Vec::new(),
            orelse: Box::new(one(
                Vec::new(),
                MirTerm::Break {
                    label: Some(LoopLabel(0)),
                    values: Vec::new(),
                },
            )),
        };
        let dead_continue = one(
            vec![MirInstr::Loop {
                label: Some(LoopLabel(0)),
                operands: Vec::new(),
                args: Vec::new(),
                results: Vec::new(),
                body: Box::new(one(
                    vec![breaking_if],
                    MirTerm::Continue {
                        label: Some(LoopLabel(0)),
                        values: Vec::new(),
                    },
                )),
            }],
            MirTerm::Return(None),
        );
        let outer_continue = one(
            vec![MirInstr::Loop {
                label: Some(LoopLabel(0)),
                operands: Vec::new(),
                args: Vec::new(),
                results: Vec::new(),
                body: Box::new(one(
                    vec![MirInstr::Loop {
                        label: Some(LoopLabel(1)),
                        operands: Vec::new(),
                        args: Vec::new(),
                        results: Vec::new(),
                        body: Box::new(one(
                            vec![MirInstr::If {
                                results: Vec::new(),
                                cond: Reg(0),
                                then: Box::new(one(
                                    Vec::new(),
                                    MirTerm::Continue {
                                        label: Some(LoopLabel(0)),
                                        values: Vec::new(),
                                    },
                                )),
                                else_args: Vec::new(),
                                elifs: Vec::new(),
                                orelse: Box::new(one(
                                    Vec::new(),
                                    MirTerm::Break {
                                        label: Some(LoopLabel(1)),
                                        values: Vec::new(),
                                    },
                                )),
                            }],
                            MirTerm::Unreachable,
                        )),
                    }],
                    MirTerm::Break {
                        label: Some(LoopLabel(0)),
                        values: Vec::new(),
                    },
                )),
            }],
            MirTerm::Return(None),
        );
        let match_to_orelse = one(
            vec![MirInstr::Loop {
                label: Some(LoopLabel(0)),
                operands: Vec::new(),
                args: Vec::new(),
                results: Vec::new(),
                body: Box::new(one(
                    vec![MirInstr::Match {
                        results: Vec::new(),
                        else_args: Vec::new(),
                        cases: vec![
                            mojito_mir::mir::MirCase {
                                args: Vec::new(),
                                body: one(Vec::new(), MirTerm::MatchNext(Vec::new())),
                            },
                            mojito_mir::mir::MirCase {
                                args: Vec::new(),
                                body: one(Vec::new(), MirTerm::MatchNext(Vec::new())),
                            },
                        ],
                        orelse: Box::new(one(Vec::new(), MirTerm::Yield(Vec::new()))),
                    }],
                    MirTerm::Continue {
                        label: Some(LoopLabel(0)),
                        values: Vec::new(),
                    },
                )),
            }],
            MirTerm::Unreachable,
        );
        for (blocks, edges) in [
            (raising_body, 0),
            (dead_continue, 0),
            (outer_continue, 1),
            (match_to_orelse, 1),
        ] {
            let function = body(blocks);
            assert_eq!(structured_back_edges(&function.body), edges);
        }
    }
}
