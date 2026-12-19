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
//! One run instantiates a callee once per owner type and compile-time
//! arguments: a later call binding it alike, with no callable binder bound,
//! splices a copy of that instance.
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
use mojito_checked::checked::CheckedResultAdapter;
use mojito_checked::checked::ComptimeSequence;
use mojito_checked::declaration::InlineLevel;
use mojito_common::token::SourceSpan;
use mojito_hir::hir::VarId;
use mojito_mir::mir::inline_cost::COMPTIME_FOR_ITERATIONS;
use mojito_mir::mir::visit::{
    MutTypeVisitor, ParamArgSite, ParamDeclSite, TySite, walk_function_mut,
};
use mojito_mir::mir::{
    Const, ConstructionTypes, ConsumeJudge, LoopLabel, MirBlock, MirDeclarations, MirFunction,
    MirFunctionDeclaration, MirInstr, MirLoc, MirOp, MirParamArg, MirPlace, MirRefinedBound,
    MirTerm, Proj, Raises, Reg, RegionFrame, RegisterTable, Signature, TypeConstructionError,
    construct_type_parameters, defined_registers, dunder_method_call, for_each_register,
    forward_trivial_lifecycles, fresh_register, instruction_regions, instruction_regions_mut,
    instruction_subscript_call, instruction_subscript_call_mut, loop_breaks_mut,
    loop_continues_mut, lower_copies_and_moves, lower_pointer_consumes, member_receiver_ty,
    name_constructors, operator_method, pass_result_slots, receiver_value_ty, region_exit,
    with_removed_argument_forwards_erased, without_removed_arguments,
};
use mojito_types::ct::CtValue;
use mojito_types::origin::Origin;
use mojito_types::param_expr::{
    MetaTy, ParamBindings, ParamContext, ParamError, ParamExpr, ParamId, ParamKind, ParamRef,
};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    FieldIndex, LaneMask, ParamDecl, Ty, TyArg, TyKind, TyRewrite, VariantIndex, default_literal,
    names_binder, nominal_parts, pack_spread, replace_argument_parameters, replace_parameters,
    replace_value_parameters, rewrite_ty, rewrite_tyargs,
};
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

/// The [`inline_cost`] from which a plain `@always_inline` callee keeps its
/// calls: the pin inlines a body of 31 `s += x` statements over `var s =
/// x` and keeps one of 32, once its pipeline cleaned it. Upstream's
/// `shouldInline` compares `getNumOperations`, every op of the generator,
/// against `getInlineThreshold`'s 35 at `-O3`, and this count leaves out
/// three operations every body holds there.
pub const INLINE_SIZE_BOUND: usize = 32;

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
        // its lifecycles are named, and its methods called directly.
        if !admission.after_elaboration() {
            name_spliced_lifecycles(function, declarations);
            mojito_mir::mir::call_resolved_methods(function, declarations);
        }
        super::simplify_cf::fold_inlined_scopes(function);
    }
    changed
}

/// Name the constructor of every copy and move, and the destructor of
/// every drop and storage destroy, of `function` after a splice, and lower
/// each named one to its call, a storage destroy's as `lower-lit` lowers
/// it ([`lower_pointer_consumes`]); then make each copy and move that
/// runs no code in any instance the value itself
/// ([`forward_trivial_lifecycles`]).
///
/// A splice binds a generic callee's parameters, so a lifecycle site of a
/// symbolic type, which named none in the callee, has a concrete type in
/// the caller, as upstream's `inlineGeneratorCall` substitutes the
/// callee's parameter application into the destructor and constructor
/// calls insertion left; naming is a function of the site's type alone.
fn name_spliced_lifecycles(function: &mut MirFunction, declarations: &MirDeclarations) {
    name_constructors(function, declarations);
    super::name_destructors(function, declarations);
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

/// What a call binds its callee's owner's compile-time parameters to.
enum Owner<'c> {
    /// Nothing: the owner has none, or the call's type is `Self` in a body
    /// of its own member, whose binders are the callee's too.
    Unbound,
    Applied(OwnerInstance<'c>),
}

/// The parametric struct a callee is a member of, at the type a call
/// instantiates it.
struct OwnerInstance<'c> {
    /// The call's receiver or result type, an application of `template`.
    ty: Ty,
    decls: std::borrow::Cow<'c, [ParamDecl]>,
    /// The struct's whole declared list, which `ty`'s arguments follow.
    declared: &'c [ParamDecl],
    /// The struct's fields, which a member read of the same spelling names
    /// rather than a binder.
    fields: &'c [(String, Ty)],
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

/// The constant a read of the parameter value `value` at `ty` is: its
/// typed constant when closed, the parameter expression otherwise.
fn parameter_constant(value: &ParamExpr, ty: Option<&Ty>) -> Const {
    value
        .as_constant()
        .and_then(|constant| Const::of_parameter_value(constant, ty))
        .unwrap_or_else(|| Const::Param(value.clone()))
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

/// The referent behind any number of reference layers.
fn peel_refs(ty: &Ty) -> &Ty {
    let mut ty = ty;
    while let TyKind::Ref(reference) = ty.kind() {
        ty = &reference.referent;
    }
    ty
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
    if !signature.returns_reference() && matches!(signature.ret_ty().kind(), TyKind::None) {
        Returned::None
    } else {
        Returned::Value
    }
}

/// The declaration of `name`, when every binder of the regions it, and
/// each declaration it is nested in, is declared in is in scope everywhere
/// in a call `caller` makes: a binder of the caller's own scope or of a
/// `comptime for` region whose binder `loop_binders` holds, enclosing the
/// call. A body declared in a `comptime for` inlines only inside that
/// loop, whose binder the inlined body names itself.
fn scoped_declaration<'d>(
    declarations: &'d MirDeclarations,
    caller: &str,
    loop_binders: &[ParamId],
    name: &str,
) -> Option<&'d MirFunctionDeclaration> {
    let declaration = declarations.function(name)?;
    let caller_scope = caller_scope(declarations, caller);
    let mut link = Some(declaration);
    while let Some(current) = link {
        if !current
            .region_binders
            .iter()
            .map(ParamDecl::id)
            .all(|id| caller_scope.contains(&id) || loop_binders.contains(id))
        {
            return None;
        }
        link = current
            .enclosing
            .as_deref()
            .and_then(|name| declarations.function(name));
    }
    Some(declaration)
}

/// The binders in scope everywhere in `caller`'s body: those of the
/// regions it, and each declaration it is nested in, is declared in, and
/// of the struct each is a member of.
fn caller_scope<'d>(declarations: &'d MirDeclarations, caller: &str) -> Vec<&'d ParamId> {
    let mut scope = Vec::new();
    let mut link = Some(caller);
    while let Some(current) = link {
        if let Some(structure) = mojito_symbol::symbol::split_method_symbol(current)
            .and_then(|(owner, _)| declarations.structure(owner))
        {
            scope.extend(structure.param_decls.iter().map(ParamDecl::id));
        }
        let declaration = declarations.function(current);
        if let Some(declaration) = declaration {
            scope.extend(
                declaration
                    .argument_binders()
                    .chain(&declaration.region_binders)
                    .map(ParamDecl::id),
            );
        }
        link = declaration.and_then(|declaration| declaration.enclosing.as_deref());
    }
    scope
}

/// The struct whose method `callee` is, instantiated at `ty`, the type of
/// a call's receiver or result, the call made in `caller` by a pass
/// admitting callees by `admission`; `None` when `ty` is no application
/// of it. The struct is the one `callee`'s receiver parameter names, or
/// `template` when the callee takes no receiver: the clone of a method
/// that removed it, whose call spells the receiver's type, or an
/// initializer, whose `out self` result names it.
///
/// After elaboration a callee is an instance, its owner's binders already
/// bound, as upstream's `AutomaticInline` and mandatory inliner meet only
/// concrete generators: there is nothing to bind, and the owner's template
/// need not survive among the declarations (`SIMD`, whose instances keep
/// its name).
fn owner_instance<'d>(
    admission: Admission,
    caller: &str,
    (callee, template): (&MirFunction, Option<&str>),
    ty: &Ty,
    declarations: &'d MirDeclarations,
) -> Option<Owner<'d>> {
    if admission.after_elaboration() {
        return Some(Owner::Unbound);
    }
    let receiver;
    let template = if let Some(template) = template {
        template
    } else {
        receiver = mojito_mir::mir::body_slot_ty(callee, 0)?;
        nominal_parts(&receiver)?.0
    };
    let structure = declarations.structure(template)?;
    let decls = structure.argument_view();
    // An origin's `mut=` binder is no argument binder, but `Self` holds
    // it, so a body's types may read it.
    if decls.is_empty()
        && ParamDecl::mutability_binders(&structure.param_decls)
            .next()
            .is_none()
    {
        return Some(Owner::Unbound);
    }
    // Whether the caller is `template` or one of its members.
    let member_of = caller == template
        || mojito_symbol::symbol::split_method_symbol(caller)
            .is_some_and(|(owner, _)| owner == template);
    match ty.kind() {
        // `Self` in a body of the struct's own member, the struct at its
        // own parameters (`SIMD[dtype, length]` included), binds them to
        // themselves: they are the callee's too.
        _ if let Some((name, arguments)) = nominal_parts(ty)
            && name == template
            && member_of
            && *arguments == *ParamDecl::self_arguments(&structure.param_decls) =>
        {
            Some(Owner::Unbound)
        }
        _ if nominal_parts(ty).is_some_and(|(name, _)| name == template) => {
            Some(Owner::Applied(OwnerInstance {
                ty: ty.clone(),
                decls,
                declared: &structure.param_decls,
                fields: &structure.fields,
            }))
        }
        _ => None,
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
    if owner.is_none()
        && declaration.argument_binders().next().is_none()
        && arguments
            .mutabilities(&declaration.param_decls)
            .next()
            .is_none()
    {
        return arguments
            .binding(&declaration.param_decls)
            .is_empty()
            .then_some((Cow::Borrowed(callee), Cow::Borrowed(declaration)));
    }
    let mut instantiation =
        Instantiation::new(declaration, owner, arguments, (declarations, caller))?;
    let mut instance = declaration.clone();
    for ty in instance
        .param_types
        .iter_mut()
        .chain(std::iter::once(&mut instance.ret_ty))
        .chain(&mut instance.error_ty)
    {
        *ty = instantiation.instantiate(ty).ok()?;
    }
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
    instantiation.read_binders(&mut function);
    let mut blocks = std::mem::take(&mut function.body);
    fold_witnesses(&mut blocks, &function, declarations);
    forget_spelled_bounds(&mut blocks, &function.reg_types, declarations);
    adopt_callee_binders(&mut blocks, &function);
    function.body = blocks;
    Some((Cow::Owned(function), Cow::Owned(instance)))
}

/// Fold each witness lookup the substitution closed in `blocks`.
///
/// `blocks` is the body of `function`, whose own blocks are taken. A call
/// through a bound whose receiver the substitution made a struct, a `SIMD`
/// application included, is respelled to the member that struct's witness
/// table records for the call's requirement, as upstream's substitution
/// folds the witness lookup:
/// a method call takes the member's own compile-time parameter
/// declarations, which its arguments bind by position as they bound the
/// requirement's, the implicit pair of a `ref` argument by name
/// ([`witness_instantiation`]). A call whose result the checker adapts, or
/// whose result ABI or parameter count differs from the member's, keeps the
/// dispatch,
/// and so does a call on an inflated function type whose callee is a nested
/// body: its leading arguments apply the body's generator to the instance
/// it is declared in, which the elaborator names wherever the call lands.
fn fold_witnesses(block: &mut MirBlock, function: &MirFunction, declarations: &MirDeclarations) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            fold_witnesses(region, function, declarations);
        }
        if let Some(recv) = instruction.method_receiver()
            && function
                .reg_types
                .get(&recv.0)
                .and_then(mojito_symbol::symbol::inflated_callee)
                .and_then(|callee| declarations.function(&callee.symbol))
                .is_some_and(|declaration| declaration.enclosing.is_some())
        {
            continue;
        }
        // An inflated function type's witness is its callee.
        if let Some(bound) = mojito_mir::mir::direct_from_inflated_bound_call(instruction, function)
        {
            if let MirInstr::Call {
                func,
                param_arg_regs,
                ..
            } = &mut **instruction
                && let Some(declaration) = declarations.function(&func.0)
            {
                mojito_mir::mir::witness_arguments(
                    &bound,
                    &declaration.param_decls,
                    param_arg_regs,
                );
            }
            continue;
        }
        let Some(member) = witness_of(instruction, function, declarations) else {
            continue;
        };
        let Some(declaration) = declarations.function(&member) else {
            continue;
        };
        // A witness call folds as the call of its requirement: one the
        // fold leaves naming the requirement stays the witness call.
        let witness_call = mojito_mir::mir::witness_method_call(instruction)
            .map(|method_call| std::mem::replace(&mut instruction.instr, method_call));
        fold_witness(instruction, &member, declaration);
        if let Some(witness_call) = witness_call
            && matches!(&mut **instruction, MirInstr::MethodCall { resolved: Some(target), .. }
                if mojito_symbol::symbol::is_trait_dispatch_symbol(target))
        {
            **instruction = witness_call;
        }
    }
}

/// Name `member`, declared by `declaration`, the witness of the
/// requirement `instruction` calls through a bound, where the call's
/// result and compile-time arguments bind it ([`fold_witnesses`]).
fn fold_witness(instruction: &mut MirInstr, member: &str, declaration: &MirFunctionDeclaration) {
    match instruction {
        // An iteration step copies its element out of a reference
        // the member returns: one that returns the element itself
        // needs no adapter. The destination keeps the element's
        // value type either way.
        MirInstr::MethodCall {
            resolved,
            reference_result: None,
            result_adapter: result_adapter @ Some(_),
            receiver_convention,
            param_decls,
            param_arg_regs,
            instantiated_args,
            ..
        } if result_adapter
            .as_ref()
            .is_some_and(|adapter| adapter.kind == CheckedResultAdapter::CopyIteratorReference)
            && declaration.argument_view().len() == ParamDecl::argument_view(param_decls).len()
            && let Some(arguments) =
                witness_instantiation(param_decls, &declaration.param_decls, instantiated_args) =>
        {
            *resolved = Some(SymbolRef::new(member));
            *instantiated_args = arguments;
            mojito_mir::mir::witness_arguments(
                param_decls,
                &declaration.param_decls,
                param_arg_regs,
            );
            param_decls.clone_from(&declaration.param_decls);
            if !declaration.returns_reference {
                *result_adapter = None;
            }
            if receiver_convention.is_none() {
                *receiver_convention = declaration.receiver_convention;
            }
        }
        MirInstr::MethodCall {
            resolved,
            reference_result,
            result_adapter: None,
            param_decls,
            param_arg_regs,
            instantiated_args,
            ..
        } if declaration.returns_reference == reference_result.is_some()
            && declaration.argument_view().len() == ParamDecl::argument_view(param_decls).len()
            && let Some(arguments) =
                witness_instantiation(param_decls, &declaration.param_decls, instantiated_args) =>
        {
            *resolved = Some(SymbolRef::new(member));
            *instantiated_args = arguments;
            mojito_mir::mir::witness_arguments(
                param_decls,
                &declaration.param_decls,
                param_arg_regs,
            );
            param_decls.clone_from(&declaration.param_decls);
        }
        // An operator through a bound is its member's call once
        // the receiver is a struct, as a struct operator is.
        MirInstr::BinOp {
            op,
            dest,
            a,
            b,
            raises,
            ..
        } if declaration.argument_binders().next().is_none()
            && let Some(method) = operator_method(*op) =>
        {
            let mut call = dunder_method_call(
                *dest,
                *a,
                method,
                Some(SymbolRef::new(member)),
                raises.take(),
                vec![*b],
            );
            if let MirInstr::MethodCall {
                receiver_convention,
                ..
            }
            | MirInstr::CallParam {
                receiver_convention,
                ..
            } = &mut call
            {
                *receiver_convention = declaration.receiver_convention;
            }
            *instruction = call;
        }
        MirInstr::BinOp { resolved, .. } if declaration.argument_binders().next().is_none() => {
            *resolved = Some(SymbolRef::new(member));
        }
        instruction => {
            // The call's application keeps one argument per binder
            // of the witness it now names.
            if let Some(call) = instruction_subscript_call_mut(instruction)
                && declaration.argument_view().len()
                    == ParamDecl::argument_view(&call.param_decls).len()
                && declaration.param_decls.len() == call.instantiated_args.len()
            {
                call.target = SymbolRef::new(member);
                mojito_mir::mir::witness_arguments(
                    &call.param_decls,
                    &declaration.param_decls,
                    &mut call.param_arg_regs,
                );
                call.param_decls.clone_from(&declaration.param_decls);
            }
        }
    }
}

/// The compile-time arguments a call through a requirement declaring
/// `contract` gives the witness declaring `decls`, from the requirement's
/// `arguments`: each binder the call binds by position takes the argument
/// at its position among the requirement's, and the implicit pair of a
/// `ref` argument (`$self_is_mut`, `$self_is_origin`) takes the
/// requirement's binder of the same name, as each is solved from the same
/// operand. A witness that does not take the argument by `ref` declares no
/// pair, and its arguments leave the requirement's out. `None` when the
/// witness declares a pair the requirement does not, which the elaborator
/// solves where it resolves the dispatch. A list that does not cover
/// `contract` is kept as it is.
fn witness_instantiation(
    contract: &[ParamDecl],
    decls: &[ParamDecl],
    arguments: &[TyArg],
) -> Option<Vec<TyArg>> {
    if arguments.len() != contract.len() {
        return Some(arguments.to_vec());
    }
    let implicit = |decl: &ParamDecl| mojito_ast::ast::ref_binder_owner(decl.name()).is_some();
    let mut positional = contract
        .iter()
        .zip(arguments)
        .filter(|(decl, _)| !implicit(decl))
        .map(|(_, argument)| argument);
    decls
        .iter()
        .map(|decl| {
            if implicit(decl) {
                contract
                    .iter()
                    .position(|candidate| candidate.name() == decl.name())
                    .and_then(|index| arguments.get(index))
                    .cloned()
            } else {
                positional.next().cloned()
            }
        })
        .collect()
}

/// Give each indirect call of `block` whose callee the substitution made a
/// generic callable, and each `def[...]` bound's `__call__` whose receiver
/// it made another generic bound, the callee's own compile-time parameter
/// declarations: a call through a callable binder named the contract's,
/// which the call's arguments bind by position as they bind the callee's,
/// so each argument takes the name of the callee's declaration at its
/// position, as upstream's substitution of the binder's type respells the
/// call's parameter list.
fn adopt_callee_binders(block: &mut MirBlock, function: &MirFunction) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            adopt_callee_binders(region, function);
        }
        let callee = match &**instruction {
            MirInstr::CallIndirect { callee, .. } => function
                .reg_types
                .get(&callee.0)
                .filter(|ty| matches!(ty.kind(), TyKind::GenericFunc(_))),
            MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } => {
                mojito_mir::mir::bound_call_contract(instruction, &function.reg_types)
                    .zip(instruction.method_receiver())
                    .and_then(|(_, recv)| function.reg_types.get(&recv.0))
                    .map(mojito_mir::mir::receiver_value_ty)
                    .and_then(mojito_types::types::callable_contract_ty)
            }
            _ => None,
        };
        let Some(TyKind::GenericFunc(generic)) = callee.map(Ty::kind) else {
            continue;
        };
        let (MirInstr::CallIndirect {
            param_decls,
            param_arg_regs,
            ..
        }
        | MirInstr::MethodCall {
            param_decls,
            param_arg_regs,
            ..
        }
        | MirInstr::CallParam {
            param_decls,
            param_arg_regs,
            ..
        }) = &mut **instruction
        else {
            continue;
        };
        if generic.argument_view().len() == ParamDecl::argument_view(param_decls).len() {
            mojito_mir::mir::witness_arguments(param_decls, &generic.decls, param_arg_regs);
            param_decls.clone_from(&generic.decls);
        }
    }
}

/// Record on each call in `block` through a bound its receiver's type
/// parameter spells the bound itself, as its `refined_bound`.
///
/// Upstream's call names `@Trait::method` whatever its receiver's type,
/// and substitution rewrites only the witness's type: a receiver the
/// substitution makes a pack element (`Ts[i]`), a conditional type, or any
/// other type spelling no bound still binds the requirement through the
/// bound recorded here. [`forget_spelled_bounds`] drops it again where the
/// substituted receiver's own bounds bind the requirement.
fn record_selecting_bounds(
    block: &mut MirBlock,
    reg_types: &HashMap<u32, Ty>,
    declarations: &MirDeclarations,
) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            record_selecting_bounds(region, reg_types, declarations);
        }
        let (MirInstr::MethodCall {
            recv: receiver,
            resolved: Some(target),
            refined_bound: refined_bound @ None,
            ..
        }
        | MirInstr::BinOp {
            a: receiver,
            resolved: Some(target),
            refined_bound: refined_bound @ None,
            ..
        }) = &mut **instruction
        else {
            continue;
        };
        let receiver = reg_types.get(&receiver.0);
        if declarations
            .call_requirement(target, receiver, None)
            .is_none()
        {
            continue;
        }
        if let Some(TyKind::Param { bounds, .. }) =
            receiver.map(|receiver| receiver_value_ty(receiver).kind())
        {
            *refined_bound = Some(MirRefinedBound::boxed(bounds.clone()));
        }
    }
}

/// Drop each `refined_bound` in `block` that no longer selects anything:
/// one on a call [`fold_witnesses`] named its witness's member, and one its
/// receiver's own type parameter bounds already answer, as the check
/// records one only where it differs from what the receiver spells.
fn forget_spelled_bounds(
    block: &mut MirBlock,
    reg_types: &HashMap<u32, Ty>,
    declarations: &MirDeclarations,
) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            forget_spelled_bounds(region, reg_types, declarations);
        }
        let (MirInstr::MethodCall {
            recv: receiver,
            resolved: Some(target),
            refined_bound: refined_bound @ Some(_),
            ..
        }
        | MirInstr::BinOp {
            a: receiver,
            resolved: Some(target),
            refined_bound: refined_bound @ Some(_),
            ..
        }) = &mut **instruction
        else {
            continue;
        };
        if !mojito_symbol::symbol::is_trait_dispatch_symbol(target)
            || declarations
                .call_requirement(target, reg_types.get(&receiver.0), None)
                .is_some()
        {
            *refined_bound = None;
        }
    }
}

/// The member `instruction`'s receiver's witness table records for the
/// requirement it calls through a bound, when it calls one.
fn witness_of(
    instruction: &MirInstr,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Option<String> {
    let requirement = match instruction {
        MirInstr::MethodCall {
            resolved: Some(target),
            ..
        }
        | MirInstr::BinOp {
            resolved: Some(target),
            ..
        } => target,
        MirInstr::CallParam { callee, .. } if !mojito_mir::mir::is_destroy_witness(callee) => {
            &callee.requirement
        }
        MirInstr::CallParam { .. } => return None,
        instruction => &instruction_subscript_call(instruction)?.target,
    };
    if !mojito_symbol::symbol::is_trait_dispatch_symbol(requirement) {
        return None;
    }
    let receiver = member_receiver_ty(function, instruction)?;
    // A `def(...)` bound spelled over the callee's binders names its
    // requirement under a signature the struct's table never spells: its
    // conformance answers it.
    declarations
        .witness(receiver, requirement)
        .or_else(|| {
            mojito_symbol::symbol::is_callable_contract_dispatch(requirement)
                .then(|| declarations.callable_witness(receiver))
                .flatten()
        })
        .map(str::to_string)
}

/// `arguments`, an application's of a struct declaring `decls`, one per
/// binder: a struct keyed on its lone pack and applied element by element
/// (`Tuple[Int, String]`) binds the pack to the element list, as the
/// elaborator binds it, its literal-typed elements materialized; `None`
/// when the arguments do not cover the binders.
fn owner_binder_arguments<'a>(
    decls: &[ParamDecl],
    arguments: &'a [TyArg],
) -> Option<Cow<'a, [TyArg]>> {
    if let Some(mut declared) = mojito_types::types::lone_pack_arguments(decls, arguments) {
        if let Some(first) = declared.first_mut()
            && let Some(elements) = first.type_list_elements()
        {
            *first = TyArg::type_list(elements.iter().map(default_literal).collect());
        }
        return Some(Cow::Owned(declared));
    }
    let binding: Vec<TyArg> = without_origins(arguments).cloned().collect();
    (binding.len() == decls.len()).then_some(Cow::Owned(binding))
}

/// `arguments` without its origin arguments, which bind no binder: a
/// declaration's binders are its type and value parameters, and its
/// origin parameters stay symbolic in the body as in an instance of it.
fn without_origins(arguments: &[TyArg]) -> impl Iterator<Item = &TyArg> {
    arguments
        .iter()
        .filter(|argument| !matches!(argument, TyArg::Origin(..)))
}

/// A call's compile-time arguments, as the call's instantiated arguments
/// carry them.
struct Arguments<'a> {
    compile_time: &'a [TyArg],
}

impl Arguments<'_> {
    /// The arguments that bind a binder of `decls`, the callee's whole
    /// declared list, each with its function: the call holds one for every
    /// declared parameter, and its origin binders bind nothing an inlined
    /// body reads, their origins erased; their `mut=` binders bind apart
    /// ([`Self::mutabilities`]).
    fn binding(&self, decls: &[ParamDecl]) -> Vec<&TyArg> {
        let whole = self.compile_time.len() == decls.len();
        self.compile_time
            .iter()
            .enumerate()
            .filter(
                |(index, argument)| match decls.get(*index).filter(|_| whole) {
                    Some(decl) => decl.is_argument_binder(decls),
                    None => !matches!(argument, TyArg::Origin(..)),
                },
            )
            .map(|(_, argument)| argument)
            .collect()
    }

    /// The value each origin `mut=` binder of `decls`, the callee's whole
    /// declared list, takes, where the call decides it: a body's types
    /// read it beside the origin.
    fn mutabilities<'a>(
        &'a self,
        decls: &'a [ParamDecl],
    ) -> impl Iterator<Item = (&'a ParamDecl, &'a TyArg)> + 'a {
        (self.compile_time.len() == decls.len())
            .then(|| {
                decls
                    .iter()
                    .zip(self.compile_time.iter())
                    .filter(move |(decl, argument)| {
                        decl.is_origin_mutability_binder(decls) && !argument.leaves_open(decl)
                    })
            })
            .into_iter()
            .flatten()
    }
}

/// What a binder was bound to.
enum Bound {
    Type,
    /// A value binder's argument.
    Value(ParamExpr),
    /// A callable value binder's argument: a function, which binds the
    /// binder's parameter constant.
    Callable,
}

/// A callee's compile-time parameters bound to a call's arguments, as an
/// environment of [`replace_parameters`].
struct Instantiation<'d> {
    context: ParamContext,
    /// What closes an associated projection the substitution made
    /// concrete.
    declarations: &'d MirDeclarations,
    bindings: ParamBindings,
    /// The origin each of the owner's origin binders takes from the call's
    /// type, keyed by the binder's id: a member's `Self.o`.
    origins: HashMap<u32, mojito_types::origin::Origin>,
    /// Each owner value binder's spelling, which names the receiver's
    /// member a read of it loads, and its argument.
    members: Vec<(String, ParamExpr)>,
    /// The callee's type binders, which a site may name only to rename.
    types: Vec<ParamRef>,
    /// The owner's origin `mut=` binders the call leaves undecided, which a
    /// substituted type defers as their origins
    /// ([`mojito_types::types::defer_mutability_reads`]).
    open_mutabilities: Vec<mojito_types::param_expr::ParamId>,
}

impl<'d> Instantiation<'d> {
    /// The binding of `owner`'s binders to its type's arguments, and of
    /// `declaration`'s own to `arguments`, one per binder in declaration
    /// order, which may restate the owner's first; `None` for a binder or
    /// argument this pass does not bind.
    ///
    /// A binder's constraints, the declaration's `where` clauses, and its
    /// availability as a conditional member bind nothing: the checker
    /// judged them at the call, as the pin judges a clause there (a call
    /// from a generic caller without the evidence is rejected as "lacking
    /// evidence to prove correctness"), so the inlined body carries none.
    fn new(
        declaration: &MirFunctionDeclaration,
        owner: Option<&OwnerInstance<'_>>,
        arguments: &Arguments<'_>,
        (declarations, caller): (&'d MirDeclarations, &str),
    ) -> Option<Self> {
        let caller_scope = caller_scope(declarations, caller);
        // An argument that is the binder's own reference, where the binder
        // is in scope in the caller, names the caller's binder: the caller
        // is a member of the callee's struct, at its own parameters or at
        // another instance keeping one of them (`SIMD[DType.bool, length]`
        // in a `SIMD` member). The binding is the identity, as upstream's
        // substitution of a declaration's parameters by references to
        // themselves is, so the body keeps naming it.
        let identity = |decl: &ParamDecl, argument: &TyArg| {
            argument.leaves_open(decl) && caller_scope.contains(&decl.id())
        };
        let decls = &declaration.argument_view();
        let covered = owner.map_or(0, |owner| restated_owner_binders(&owner.decls, decls));
        let own = &decls[covered..];
        let mutabilities: Vec<(ParamDecl, TyArg)> = arguments
            .mutabilities(&declaration.param_decls)
            .map(|(decl, argument)| (decl.clone(), argument.clone()))
            .collect();
        let arguments = arguments.binding(&declaration.param_decls);
        let own_arguments = if arguments.len() == decls.len() {
            &arguments[covered..]
        } else if arguments.len() == own.len() {
            arguments.as_slice()
        } else {
            return None;
        };
        let mut instantiation = Self {
            bindings: ParamBindings::new(),
            origins: HashMap::new(),
            members: Vec::new(),
            types: Vec::new(),
            open_mutabilities: Vec::new(),
            context: ParamContext::detached(),
            declarations,
        };
        if let Some(owner) = owner {
            let (_, instance) = nominal_parts(&owner.ty)?;
            let owner_arguments = ParamDecl::instance_argument_view(owner.declared, &instance);
            let owner_arguments = owner_binder_arguments(&owner.decls, &owner_arguments)?;
            instantiation.origins = ParamDecl::instance_origins(owner.declared, &instance)
                .map(|(id, origin)| (id.0, origin.clone()))
                .collect();
            // Each origin `mut=` binder takes the instance's argument, else
            // the mutability the instance's governed origin decides alone;
            // one neither decides is deferred wherever a type reads it, as
            // its origin is.
            for (decl, argument) in ParamDecl::aligned_pairs(owner.declared, &instance) {
                if !decl.is_origin_mutability_binder(owner.declared) {
                    continue;
                }
                let decided = match argument {
                    argument if argument.leaves_open(decl) => {
                        governed_origin(owner.declared, decl, &instance)
                            .and_then(Origin::static_mutability)
                            .map(|mutable| TyArg::value(CtValue::Bool(mutable)))
                    }
                    argument => Some(argument.clone()),
                };
                match decided {
                    Some(argument) => {
                        instantiation.bind(decl, &argument);
                    }
                    None => instantiation.open_mutabilities.push(decl.id().clone()),
                }
            }
            for (decl, argument) in owner.decls.iter().zip(owner_arguments.iter()) {
                if identity(decl, argument) {
                    continue;
                }
                match instantiation.bind(decl, argument)? {
                    Bound::Value(value)
                        if !owner.fields.iter().any(|(field, _)| field == decl.name()) =>
                    {
                        instantiation.members.push((decl.name().to_string(), value));
                    }
                    Bound::Callable => return None,
                    Bound::Value(_) | Bound::Type => {}
                }
            }
        }
        for (decl, argument) in own.iter().zip(own_arguments) {
            if identity(decl, argument) {
                continue;
            }
            instantiation.bind(decl, argument)?;
        }
        for (decl, argument) in &mutabilities {
            instantiation.bind(decl, argument);
        }
        Some(instantiation)
    }

    /// Bind the binder `decl` to `argument`, a value binder of function
    /// type to the function symbol the call carries; `None` for a binder
    /// or argument this pass does not bind: a value only the elaborator
    /// folds (a deferred or marker value), a callable binder left open
    /// over the caller's, or an owner pack over a computed list.
    fn bind(&mut self, decl: &ParamDecl, argument: &TyArg) -> Option<Bound> {
        match (decl, argument) {
            (
                ParamDecl::Type {
                    id,
                    name,
                    variadic: false,
                    ..
                },
                TyArg::Ty(ty),
            ) => {
                // A parameter expression naming the binder (a thunk applied
                // to it) reads its type as a shape, closed or not.
                self.bindings
                    .bind(id.clone(), self.context.type_shape(ty.clone()));
                self.bindings.bind_type(id.clone(), ty.clone());
                self.types.push(ParamRef {
                    id: id.clone(),
                    name: name.as_str().into(),
                });
                Some(Bound::Type)
            }
            // A pack binds as the elaborator binds it: its element list as
            // a value, one over the caller's binders included, and as the
            // runtime pack a spread of it expands to; a
            // caller's own pack it forwards (`f[*Us]()`) binds as that pack.
            (
                ParamDecl::Type {
                    id, variadic: true, ..
                },
                argument,
            ) => {
                let (value, ty) = match argument {
                    argument if let Some(elements) = argument.type_list_elements() => (
                        self.context.type_list(elements.clone()),
                        TyKind::RuntimePack(elements).into(),
                    ),
                    TyArg::Ty(pack) => {
                        let TyKind::Param {
                            binder,
                            bounds,
                            trait_param,
                            ..
                        } = pack_spread(std::slice::from_ref(pack))?.kind()
                        else {
                            return None;
                        };
                        let value = self.context.decl_ref(
                            binder.id.clone(),
                            binder.name.trim_start_matches('*'),
                            MetaTy::type_pack_of(bounds, trait_param.as_deref()),
                        );
                        (value, pack.clone())
                    }
                    _ => return None,
                };
                self.bindings.bind(id.clone(), value);
                self.bindings.bind_type(id.clone(), ty);
                self.types.push(decl.binder());
                Some(Bound::Type)
            }
            // A function symbol the call carries as a parameter attribute
            // binds the binder directly, as upstream substitutes the
            // parameter value. The function is typed at the binder's type
            // under the binders bound before it (`def(var Int) -> Int` for
            // `def(var T.Element) -> R`).
            (
                ParamDecl::Value {
                    id,
                    ty,
                    variadic: false,
                    callable_default: None,
                    ..
                },
                argument,
            ) if decl.binds_callables()
                && let Some(symbol @ CtValue::FuncSymbol(_)) = argument.as_value() =>
            {
                let value = self
                    .context
                    .constant_as(symbol.clone(), &self.instantiate(ty).ok()?)
                    .ok()?;
                self.bindings.bind(id.clone(), value);
                Some(Bound::Callable)
            }
            (
                ParamDecl::Value {
                    id,
                    callable_default: None,
                    ..
                },
                argument,
            ) if argument.is_value() && !decl.binds_callables() && !argument.leaves_open(decl) => {
                let value = self.context.intern(&argument.value_expr()?);
                self.bindings.bind(id.clone(), value.clone());
                Some(Bound::Value(value))
            }
            _ => None,
        }
    }

    /// `ty` with every bound binder replaced by its argument, the owner's
    /// origin binders by the call type's origins; an error when a bound
    /// binder survives the substitution (a pack queried under a loop
    /// binder, which only the elaborator's unrolling closes).
    fn instantiate(&self, ty: &Ty) -> Result<Ty, ParamError> {
        let ty = replace_parameters(&self.context, ty, &self.bindings, 0)?;
        let ty =
            mojito_types::types::defer_mutability_reads(&ty, &self.open_mutabilities, &|name| {
                self.declarations
                    .structure(name)
                    .map(|structure| structure.param_decls.as_slice())
            });
        let ty = mojito_types::types::bind_origin_params(&ty, &self.origins);
        let ty = rewrite_ty(&ty, &mut SelectedShapes)?;
        let ty = rewrite_ty(&ty, &mut ClosedProjections(self.declarations))?;
        if let Some(binder) = self.types.iter().find(|binder| names_binder(&ty, binder)) {
            return Err(ParamError::Unsupported(format!(
                "`{ty}` still names the bound binder `{}`",
                binder.name
            )));
        }
        Ok(ty)
    }

    /// Fold the parameter constants the substitution closed in `function`,
    /// a callable binder's bound function among them, and read each owner
    /// value binder through the receiver.
    fn read_binders(&self, function: &mut MirFunction) {
        if !self.members.is_empty() {
            read_members(&mut function.body, &self.members, &function.reg_types);
        }
        fold_parameter_constants(&mut function.body, &function.reg_types);
    }
}

impl MutTypeVisitor for Instantiation<'_> {
    type Error = ParamError;

    fn visit_ty(&mut self, ty: &mut Ty, _: TySite) -> Result<(), ParamError> {
        *ty = self.instantiate(ty)?;
        Ok(())
    }

    /// A value argument's binders are replaced, and the projections its
    /// declared type then holds closed, as [`Instantiation::instantiate`]
    /// closes a type's.
    fn visit_ty_arg(&mut self, arg: &mut TyArg) -> Result<(), ParamError> {
        *arg = if let TyArg::Ty(ty) = arg {
            TyArg::Ty(self.instantiate(ty)?)
        } else {
            let replaced = replace_argument_parameters(&self.context, arg, &self.bindings)?;
            rewrite_tyargs(&[replaced], &mut ClosedProjections(self.declarations))?.remove(0)
        };
        Ok(())
    }

    fn visit_variant_alternatives(&mut self, alternatives: &mut Vec<Ty>) -> Result<(), ParamError> {
        for ty in alternatives {
            *ty = self.instantiate(ty)?;
        }
        Ok(())
    }

    /// An index into a bound pack's alternatives closes only through the
    /// elaborator's pack logic, so one left open keeps the call.
    fn visit_variant_index(&mut self, index: &mut VariantIndex) -> Result<(), ParamError> {
        *index = index.try_map_expr(|expr| self.context.replace(expr, &self.bindings))?;
        match index {
            VariantIndex::Expr(expr)
                if matches!(expr.kind(), ParamKind::PackQuery { pack, .. }
                if pack.as_decl_ref().is_none_or(|pack| {
                    self.types.iter().any(|bound| bound.id == pack.id)
                })) =>
            {
                Err(ParamError::Unsupported(format!(
                    "an index into the bound pack of `{expr}`"
                )))
            }
            _ => Ok(()),
        }
    }

    fn visit_field_index(&mut self, index: &mut FieldIndex) -> Result<(), ParamError> {
        *index = index.try_map_expr(|expr| self.context.replace(expr, &self.bindings))?;
        Ok(())
    }

    /// A symbolic field step's index over the bound parameters; the
    /// elaborator names the field once the base struct is closed.
    fn visit_field_step(&mut self, step: &mut Proj, _: Option<&Ty>) -> Result<(), ParamError> {
        if let Proj::FieldAt(index) = step {
            *index = self.context.replace(index, &self.bindings)?;
        }
        Ok(())
    }

    fn visit_lane_mask(&mut self, mask: &mut LaneMask) -> Result<(), ParamError> {
        *mask = mask.try_map_exprs(&mut |expr| self.context.replace(expr, &self.bindings))?;
        Ok(())
    }

    fn visit_param_arg(
        &mut self,
        arg: &mut MirParamArg,
        _: ParamArgSite,
    ) -> Result<(), ParamError> {
        if let Some(expr) = &mut arg.expr {
            *expr = self.context.replace(expr, &self.bindings)?;
        }
        Ok(())
    }

    /// A contract's own binders are bound by its callee, as the elaborator
    /// leaves them.
    fn visit_param_decls(
        &mut self,
        _: &mut [ParamDecl],
        _: ParamDeclSite,
    ) -> Result<(), ParamError> {
        Ok(())
    }

    /// A compile-time application over a bound type pack (`Tuple.reverse`'s
    /// reversed element list) is applied to the bound list, which the
    /// elaborator evaluates in the caller's instance.
    fn visit_constant(&mut self, constant: &mut Const) -> Result<(), ParamError> {
        match constant {
            Const::Param(expr) => *expr = self.context.replace(expr, &self.bindings)?,
            Const::Value(value) => {
                *value = replace_value_parameters(&self.context, value, &self.bindings)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// A constructed type binder renames to the binder it is bound to; at
    /// any other binding the construction is the bound type's own, which
    /// [`instantiated`] writes.
    fn visit_param_ref(&mut self, param: &mut ParamRef) -> Result<(), ParamError> {
        if self.types.contains(param)
            && let Some(TyKind::Param { binder, .. }) =
                self.bindings.types().get(&param.id).map(Ty::kind)
        {
            *param = binder.clone();
        }
        Ok(())
    }

    /// A `comptime for` sequence closes over the bindings as a lane mask
    /// does; its loop binder stays the body's own, which the elaborator
    /// unrolls by identity in the caller as it would in the callee.
    fn visit_sequence(&mut self, source: &mut ComptimeSequence) -> Result<(), ParamError> {
        *source = source.try_map_exprs(&mut |expr| self.context.replace(expr, &self.bindings))?;
        Ok(())
    }
}

/// An initializer witness call in an inlined body names the bound type
/// already: the walk substituted the binding, in the caller's terms, so the
/// witness's type closes as it is.
impl ConstructionTypes for Instantiation<'_> {
    type Error = TypeConstructionError;

    fn close(&self, ty: &Ty) -> Result<Ty, TypeConstructionError> {
        Ok(ty.clone())
    }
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

fn restated_owner_binders(owner: &[ParamDecl], decls: &[ParamDecl]) -> usize {
    let restated = decls.len() >= owner.len()
        && owner
            .iter()
            .zip(decls)
            .all(|(owner, decl)| owner.id() == decl.id());
    if restated { owner.len() } else { 0 }
}

/// The rewrite of a dependent type the substitution selected from a pack
/// bound over the caller's binders (`Ts[0]` at `Ts = [A, B]`) to the type
/// it selected, which is the type itself.
struct SelectedShapes;

impl TyRewrite for SelectedShapes {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        let TyKind::Dependent(dependent) = ty.kind() else {
            return None;
        };
        let ParamKind::TypeShape(shape) = dependent.expr().kind() else {
            return None;
        };
        rewrite_ty(shape, self).ok()
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        Ok(expr.clone())
    }
}

/// The rewrite of an associated projection the substitution made concrete
/// (`T.IteratorType[o]` at `T = List[Int]`) to the type its struct declares
/// for it, inside out, as upstream's substitution resolves the alias from
/// the conformance's witness: one the struct does not declare closed keeps
/// its rewritten base, for the elaborator to solve.
struct ClosedProjections<'d>(&'d MirDeclarations);

impl TyRewrite for ClosedProjections<'_> {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        let TyKind::Assoc { base, name, args } = ty.kind() else {
            return None;
        };
        let base = rewrite_ty(base, self).ok()?;
        let args = args
            .iter()
            .map(|arg| match arg {
                TyArg::Ty(ty) => rewrite_ty(ty, self).map(TyArg::Ty),
                arg => Ok(arg.clone()),
            })
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        Some(
            self.0
                .associated_type(&base, name, &args)
                .unwrap_or_else(|| {
                    TyKind::Assoc {
                        base,
                        name: name.clone(),
                        args,
                    }
                    .into()
                }),
        )
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        Ok(expr.clone())
    }
}

/// Fold each `Const::Param` of `blocks` the substitution closed into the
/// constant its register reads it as, and an LLVM intrinsic call's closed
/// name and side-effect flag and a `pop` op's closed fast-math flag into
/// values. A `comptime if` whose one condition closed keeps its live arm
/// and an `unreachable` dead one, as its canonicalizer leaves it: the dead
/// arm was written for other bindings, and its types need not hold at
/// these.
fn fold_parameter_constants(block: &mut MirBlock, reg_types: &std::collections::HashMap<u32, Ty>) {
    for instruction in &mut block.instrs {
        purge_closed_comptime_arm(instruction);
        for region in instruction_regions_mut(instruction) {
            fold_parameter_constants(region, reg_types);
        }
        if let MirInstr::Const { dest, k } = &mut **instruction
            && let Const::Param(expr) = k
            && expr.as_constant().is_some()
        {
            *k = parameter_constant(expr, reg_types.get(&dest.0));
        }
        let constants: Vec<&mut Const> = match &mut **instruction {
            MirInstr::CallLlvmIntrinsic {
                intrinsic,
                has_side_effect,
                ..
            } => vec![intrinsic, has_side_effect],
            MirInstr::Atomic {
                ordering,
                failure_ordering,
                syncscope,
                ..
            } => std::iter::once(ordering)
                .chain(failure_ordering.as_mut())
                .chain(syncscope.as_mut())
                .collect(),
            other => other.fastmath_mut().into_iter().collect(),
        };
        for k in constants {
            if let Const::Param(expr) = k
                && let Some(value) = expr.as_constant()
            {
                *k = Const::Value(value.clone());
            }
        }
    }
}

/// Close the one condition of the `comptime if` `instruction` the
/// substitution decided, and make its dead arm one `unreachable` block.
fn purge_closed_comptime_arm(instruction: &mut MirInstr) {
    let MirInstr::ComptimeIf {
        values,
        arms,
        orelse,
        ..
    } = instruction
    else {
        return;
    };
    let [value] = values.as_mut_slice() else {
        return;
    };
    let closed = match value {
        Const::Bool(closed) => *closed,
        Const::Param(expr) => match expr.as_bool() {
            Some(closed) => closed,
            None => return,
        },
        _ => return,
    };
    *value = Const::Bool(closed);
    let dead = if closed { &mut **orelse } else { &mut arms[0] };
    *dead = MirBlock {
        instrs: Vec::new(),
        term: MirTerm::Unreachable,
    };
}

/// The origin argument `instance` gives the origin binder whose `mut=`
/// binder `decl` is, among `declared`, the struct's whole list.
fn governed_origin<'a>(
    declared: &'a [ParamDecl],
    decl: &ParamDecl,
    instance: &'a [TyArg],
) -> Option<&'a Origin> {
    let governed = ParamDecl::governing_origin(declared, decl.id())?;
    ParamDecl::instance_origins(declared, instance)
        .find(|(id, _)| *id == governed)
        .map(|(_, origin)| origin)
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
