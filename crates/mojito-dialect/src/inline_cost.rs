//! What the inliners' price of a callee decides from a type, a constant,
//! or a count: upstream's `getNumOperations`, calibrated against the pin.
//!
//! The dialects' price (`transforms::inline_cost` over a `kgen.func` or a
//! `kgen.generator`) walks its body and asks these questions of each op's
//! types and constants.

use pliron::context::Context;
use pliron::printable::Printable;
use pliron::r#type::TypeHandle;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use crate::display::is_operand_verification_message;
use crate::kgen::constant::{Constant, ConstantAttr, decided_condition};
use crate::kgen::param::ParamKey;
use crate::kgen::param::aggregate::VariantAttr;
use crate::kgen::param::generator::is_closed;
use crate::kgen::param::simd::SIMDAttr;
use crate::kgen::param::value::LiteralValue;
use crate::kgen::types::PointerType;
use crate::lit::types::{RefPackType, RefType};
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::types::{dyn_cast, isa};
use crate::value::Reg;
use crate::variadic_list::is_variadic_list;

/// The cost from which a plain `@always_inline` callee keeps its calls
/// before elaboration: the pin inlines a body of 31 `s += x` statements
/// over `var s = x` and keeps one of 32, once its pipeline cleaned it.
///
/// Upstream's `shouldInline` compares `getNumOperations`, every op of the
/// generator, against `getInlineThreshold`'s 35 at `-O3`, and this count
/// leaves out three operations every body holds there.
pub const INLINE_SIZE_BOUND: usize = 32;

/// The cost from which an undecorated callee keeps its calls.
///
/// Upstream's `shouldInlineCallee` compares `getNumOperations`, every op
/// of the callee after its nested pipeline, against `getInlineThreshold`'s
/// 50 at `-O3`, its default level; the price leaves out the three
/// operations every body holds there, as [`INLINE_SIZE_BOUND`] does for
/// `InlineParametric`'s 35.
pub const AUTOMATIC_INLINE_SIZE_BOUND: usize = 47;

/// The optimization level of Mojito's optimizing pipeline, upstream's
/// default `-O3`.
pub const OPTIMIZING_LEVEL: u8 = 3;

/// The cost from which `AutomaticInline` at `optimization_level` keeps an
/// undecorated callee's calls.
///
/// It is upstream's `getInlineThreshold`, less the three operations the
/// price leaves out, as [`AUTOMATIC_INLINE_SIZE_BOUND`] is at its default
/// level. At `-O0` it is 0, so the pass inlines the always-inline callees
/// alone.
pub const fn automatic_inline_threshold(optimization_level: u8) -> usize {
    match optimization_level {
        0 => 0,
        1 => 7,
        2 => 17,
        _ => AUTOMATIC_INLINE_SIZE_BOUND,
    }
}

/// How many times the pin counts each operation of a `comptime for`'s
/// body, which elaboration unrolls only later.
///
/// An empty `comptime for` holds 21 operations there, the loop and five times the four its body
/// holds (the `comptime if` on `has_next`, the suite's continue, the stop
/// arm's break, and the body's terminator), and each operation of the
/// suite five more, whatever the sequence and its length.
pub const COMPTIME_FOR_ITERATIONS: usize = 5;

/// What a raising call costs at the pin beyond the call and the `if` on
/// its flag with its arms' terminators.
///
/// `_ = h(x)` over a raising
/// `@no_inline` `h` holds seven operations more there, in a `try` or out
/// of a raising body, than the same call of a non-raising `h`, three of
/// them that `if` and its two terminators.
pub const RAISING_CALL_COST: usize = 4;

/// What a `pop.stack_alloc.lifetime.start` of an escaping variable costs
/// at the pin.
///
/// It is the marker `CheckLifetimes` puts at each definition of the
/// variable's value, so a reassignment `y = s` costs three with its store and
/// the end of the value it replaces, and `y += 1` through an inlined
/// `__iadd__` only its store. `var y = x` passed to a `@no_inline` `h(ref
/// x: Int)` that reads it holds four operations there beside the call,
/// and so does `x` itself, which the call materializes in a temporary.
pub const LIFETIME_START_COST: usize = 1;

/// What a `pop.stack_alloc.lifetime.end` of an escaping variable costs at
/// the pin.
///
/// It is the marker `CheckLifetimes` puts where its value dies, one for
/// every value that reaches that point, so overwriting `y` in both arms of an `if`
/// ends its old value once, before the `if`, and reading it in one arm
/// only ends it in each.
pub const LIFETIME_END_COST: usize = 1;

/// What a `try` costs at the pin beyond its parts.
///
/// An empty `try: pass except: pass` holds four operations there.
pub const TRY_COST: usize = 4;

/// What a `not` costs at the pin.
///
/// It is what a spliced `Bool.__invert__` holds, a `pop.simd.xor` of the operand and a `#kgen.simd<true>`, so
/// `sinkb(not b)` and `sinkb(~b)` cost the same there, and `sinkb(not (x
/// != x))` two more than `sinkb(x != x)`, whose `SIMD.__ne__` holds one.
pub const NOT_COST: usize = 2;

/// The key a price counts the null reference an empty `VariadicList` is
/// built over by, one constant however many lists share it.
pub const NULL_REFERENCE: &str = "null reference";

/// The key a price counts `constant` by: each value once in a scope,
/// however many operations materialize it.
///
/// A closed one's is its value and the form it stands for, whatever its
/// type: a literal's, which its type holds, is its number or its text. An
/// integer attribute's, whose class holds its type, and an expression's are the
/// attribute.
pub fn constant_key(ctx: &Context, constant: &Constant) -> String {
    let form = constant.form.as_ref();
    let spelled = form.map_or_else(String::new, |form| form.disp(ctx).to_string());
    let closed = constant.closed(ctx);
    if let Some(held) = closed.and_then(|key| key.dyn_cast::<SIMDAttr>(ctx)) {
        return format!("{spelled} {:?}", held.values);
    }
    let literal = closed.and_then(|key| {
        let text = key.as_string(ctx).map(LiteralValue::String);
        text.or_else(|| key.as_literal(ctx))
    });
    if let Some(literal) = literal {
        return format!("{spelled} {literal:?}");
    }
    if let Some(key) = closed.filter(|key| key.is_aggregate(ctx)) {
        // A `Tuple` is one price with its bare storage.
        let sequence = key.as_sequence(ctx);
        let named = key.as_struct(ctx).filter(|_| sequence.is_none());
        let symbol = named.and_then(|held| held.symbol(ctx));
        let index = key.dyn_cast::<VariantAttr>(ctx).map(|held| held.index);
        let parts: Vec<_> = (sequence.map_or_else(|| key.parts(ctx), <[ParamKey]>::to_vec))
            .iter()
            .map(|part| part.disp(ctx).to_string())
            .collect();
        return format!("{spelled} {symbol:?} {index:?} {parts:?}");
    }
    let closed = closed.and_then(|key| key.value(ctx));
    match (closed, &constant.value) {
        (Some(value), _) => format!("{spelled} {}", value.disp(ctx)),
        (None, ConstantAttr::Param(value)) => format!("{spelled} {}", value.disp(ctx)),
        (None, ConstantAttr::UninitMem(_)) => "uninitialized memory".to_string(),
    }
}

/// What the struct creation a value of `ty` comes from costs.
///
/// A `VariadicList` costs [`VARIADIC_LIST_COST`], a `VariadicPack`
/// [`VARIADIC_PACK_COST`] and [`PACK_ELEMENTS_COST`] more when it holds an
/// element, a value upstream's `LowerLIT` replaces by its one field
/// (`flattened`) nothing, and any other one.
pub fn struct_create_cost(ctx: &Context, ty: TypeHandle, flattened: bool) -> usize {
    if is_variadic_list(ctx, ty) {
        return VARIADIC_LIST_COST;
    }
    match dyn_cast::<RefPackType>(ctx, ty) {
        Some(pack) if pack.elements.is_empty() => VARIADIC_PACK_COST,
        Some(_) => VARIADIC_PACK_COST + PACK_ELEMENTS_COST,
        None if flattened => 0,
        None => 1,
    }
}

/// Whether a value of `ty` is an address: a `!kgen.pointer` or a
/// `!lit.ref`, which a call passes as the address it holds.
pub fn is_address(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<PointerType>(ctx, ty) || isa::<RefType>(ctx, ty)
}

/// Whether `ty` addresses a zero-size `!pop.array` of references, the
/// array an empty `VariadicList` is built over, which upstream passes as a
/// null reference.
pub fn empty_reference_array(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<PointerType>(ctx, ty)
        .and_then(|pointer| dyn_cast::<ArrayType>(ctx, pointer.element))
        .is_some_and(|array| {
            matches!(array.size, ArraySizeSlot::Known(0)) && isa::<RefType>(ctx, array.element)
        })
}

/// What the temporary of an owned operand of `ty` costs once elaborated.
///
/// `in_place` says the operand is a call's memory-only result, which that
/// call writes in place. It costs nothing for an address, which is the temporary
/// itself, nor for a `register_passable` value, which
/// `LowerArgConventions` passes as the value.
pub fn owned_temporary_cost(
    ctx: &Context,
    ty: TypeHandle,
    register_passable: bool,
    in_place: bool,
) -> usize {
    if is_address(ctx, ty) || register_passable {
        0
    } else {
        OWNED_TEMPORARY_COST - usize::from(in_place)
    }
}

/// Whether the `kgen.param.assert` condition `value` is closed and not
/// `False`.
///
/// Upstream's simplifier folds such a condition to `True` once the splice
/// binds its parameters, and the assertion stands in the uncleaned splice
/// until the canonicalizer erases it, whether or not the fold here reached
/// it: a builtin method's application folds to its body, but one of an
/// ordinary callable (`_integral_type_of(DType.int) == DType.int`) stays
/// an application only CTFE evaluates.
pub fn closed_condition(ctx: &Context, value: ParamKey) -> bool {
    is_closed(ctx, value) && decided_condition(ctx, value) != Some(false)
}

/// Whether the `kgen.param.assert` condition `value` still names a
/// parameter.
///
/// No fold reaches such a condition before elaboration, and the pin's body
/// holds it as an operation, cleaned or not (`comptime assert k < 3` and
/// `comptime assert k < 4` in a generic `M[k]` cost one more than the
/// first alone).
pub fn open_condition(ctx: &Context, value: ParamKey) -> bool {
    !is_closed(ctx, value)
}

/// Whether an assertion carrying `message` stands for a `pop` operation's
/// verifier, no operation at the pin ([`is_operand_verification_message`]).
pub fn verifier_assert(ctx: &Context, message: Option<&Constant>) -> bool {
    message
        .and_then(|message| message.closed(ctx)?.as_string(ctx))
        .is_some_and(is_operand_verification_message)
}

/// What a body's exits cost.
///
/// The function `raises` or not and returns a value or not. Its body holds
/// `error_returns` raises out of it, `exits` of them each ending an arm of
/// an `if` of the body's own block whose other arm yields.
///
/// Each raise out of the function costs one, its `hlcf.return %true`, and
/// the function's error slot nothing, as it is upstream's error argument.
/// A raising body that returns a value costs one more, the store into its
/// `ByRefResult`, and the `true` and `false` flags its exits return cost
/// what [`exit_flags`] leaves of them. A raising body with no raise out of
/// it costs [`RAISES_COST`] instead.
pub fn exits_cost(raises: bool, returns_value: bool, error_returns: usize, exits: usize) -> usize {
    match (raises, error_returns) {
        (false, _) => error_returns,
        (true, 0) => RAISES_COST,
        (true, _) => error_returns + usize::from(returns_value) + exit_flags(exits, error_returns),
    }
}

/// One splice of a callee into a body since the body's last `mem-2-reg` (a
/// function's `fresh_splices`), beside what its uncleaned operations cost at
/// the pin beyond the instructions it left.
///
/// `R` names a value of the body: a register, or the dialects' value, whose
/// `inline-parametric` keeps the same record pass-local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshSplice<R = Reg> {
    /// The operations the splice holds upstream beyond its instructions
    /// here: those of the callee's own fresh splices, the rebinding of its
    /// compile-time parameters, and each value it computed and stored
    /// through a parameter's address.
    pub surcharge: usize,
    /// The body's allocations of a register-passable initializer result
    /// the splice built, the callee's own splices' included: storage
    /// upstream's splice does not hold, as upstream builds such an
    /// initializer's `out self` as the value it returns.
    pub register_results: Vec<R>,
    /// The registers of the body holding an address the spliced code loads
    /// or stores through, the callee's own splices' included.
    pub touched: Vec<R>,
    /// The registers of the body holding an address the splice bound to a
    /// parameter that the spliced code neither loads nor stores through,
    /// the callee's own splices' included.
    pub dropped: Vec<R>,
    /// Whether the spliced callee returns `None`.
    pub returns_none: bool,
    /// Whether the spliced code holds an operation the body's price counts,
    /// beyond the storage and traffic of a register-passable initializer
    /// result, its own or its own splices'.
    pub leaves_operation: bool,
    /// Whether the splice built a register-passable initializer result of
    /// a struct upstream's `LowerLIT` keeps a `!kgen.struct`, one that is
    /// not a `@__transparent_wrapper` of one field.
    pub opaque_result: bool,
    /// The value of each constant the spliced code holds, its regions'
    /// included, keyed as the body's price counts constants.
    pub constants: Vec<String>,
}

impl<R: Copy> FreshSplice<R> {
    /// The record with each value `f` maps, and without each it maps to
    /// `None`: a callee's record read in the body it is spliced into.
    pub fn filter_map_registers<S>(&self, f: impl Fn(R) -> Option<S>) -> FreshSplice<S> {
        let map = |values: &[R]| values.iter().filter_map(|value| f(*value)).collect();
        FreshSplice {
            surcharge: self.surcharge,
            register_results: map(&self.register_results),
            touched: map(&self.touched),
            dropped: map(&self.dropped),
            returns_none: self.returns_none,
            leaves_operation: self.leaves_operation,
            opaque_result: self.opaque_result,
            constants: self.constants.clone(),
        }
    }
}

/// What the bodies spliced into a body since its last `mem-2-reg`
/// (`splices`, [`FreshSplice`]) cost at the pin beyond their instructions
/// here.
///
/// That is each splice's own [`FreshSplice::surcharge`], its
/// [`splice_weight`], and one for each copy of a constant beyond the first
/// that the splices left, as each uncleaned splice holds its own
/// (`sinkb(~b)` three times costs two more than three `pop.simd.xor`s with
/// one `true`). The splices a callee's own body took count only through
/// its surcharge ([`fresh_splice`]).
pub fn fresh_surcharge<R>(splices: &[FreshSplice<R>]) -> usize {
    let trigger = splices
        .iter()
        .any(|splice| splice.surcharge > 0 || !splice.constants.is_empty());
    let mut copies: HashMap<&str, usize> = HashMap::new();
    for key in splices.iter().flat_map(|splice| &splice.constants) {
        *copies.entry(key).or_default() += 1;
    }
    splices
        .iter()
        .map(|splice| splice.surcharge + splice_weight(splice, trigger))
        .sum::<usize>()
        + copies.values().map(|copies| copies - 1).sum::<usize>()
}

/// What one splice found of its own code, beside the records of the
/// callee's own fresh splices, read into the body it is spliced into
/// ([`fresh_splice`]).
pub struct SpliceFacts<R> {
    /// The addresses of the body the splice bound to a parameter that the
    /// spliced code loads or stores through.
    pub touched: Vec<R>,
    /// The addresses of the body the splice bound to a parameter that the
    /// spliced code neither loads nor stores through.
    pub dropped: Vec<R>,
    /// The body's storage for a register-passable initializer result the
    /// splice built.
    pub result_storage: Option<R>,
    /// What rebinding the callee's compile-time parameters costs
    /// ([`SymbolicReads::rebinds`]).
    pub rebinds: usize,
    /// How many values the callee computes and stores through a
    /// parameter's address other than its `out self`.
    pub computed_writes: usize,
    pub returns_none: bool,
    pub leaves_operation: bool,
    pub opaque_result: bool,
    pub constants: Vec<String>,
}

/// The record of one splice ([`FreshSplice`]) from what it found of its own
/// code (`own`) and the records of the callee's own fresh splices
/// (`nested`), read into the body it is spliced into.
///
/// Its surcharge is its own splices' surcharges, but not the weights
/// [`fresh_surcharge`] gives a body's own splices, as the pin's count of
/// a callee's own nested splices is that of their cleaned code
/// (`W(W(a).v).v` over a `builtin` callee costs what one `W` does), but
/// for one more per splice of a `None`-returning callee into a callee
/// itself returning `None`, which the pin counts as it does a further
/// top-level splice (a `nodebug` `ncas(a)` calling a `nodebug` `cas[1](a)`
/// costs one more than `cas[1](a)` does); what rebinding its compile-time
/// parameters costs; and one for each value the callee computes and
/// stores through a parameter's address other than its `out self`, the
/// temporary the pin's uncleaned splice moves into place. It keeps its own
/// splices' addresses and register results beside its own.
pub fn fresh_splice<R: Copy>(own: SpliceFacts<R>, nested: &[FreshSplice<R>]) -> FreshSplice<R> {
    let gathered = |records: fn(&FreshSplice<R>) -> &Vec<R>| -> Vec<R> {
        nested.iter().flat_map(records).copied().collect()
    };
    let nested_surcharge: usize = nested
        .iter()
        .map(|splice| splice.surcharge + usize::from(own.returns_none && splice.returns_none))
        .sum();
    FreshSplice {
        surcharge: nested_surcharge + own.rebinds + own.computed_writes,
        register_results: [
            gathered(|splice| &splice.register_results),
            own.result_storage.into_iter().collect(),
        ]
        .concat(),
        touched: [own.touched, gathered(|splice| &splice.touched)].concat(),
        dropped: [own.dropped, gathered(|splice| &splice.dropped)].concat(),
        returns_none: own.returns_none,
        leaves_operation: own.leaves_operation,
        opaque_result: own.opaque_result,
        constants: own.constants,
    }
}

/// What a walk of a generic body found it to read of values typed over its
/// compile-time parameters, `K` naming a value: what the pin's splice
/// holds for rebinding them ([`Self::rebinds`]).
pub struct SymbolicReads<K> {
    /// Each entry value typed over the parameters, the body's initializer
    /// result aside, and each address derived from one, keyed to the entry
    /// value it derives from.
    pub entries: HashMap<K, K>,
    /// The binders named by the type of a value the body reads, the
    /// initializer result's addresses aside, or by a compile-time value
    /// one of its operations carries.
    pub binders: BTreeSet<(String, u64)>,
    /// The entry values of [`Self::entries`] an operation reads, beside
    /// its terminator and building the initializer result.
    pub read_params: HashSet<K>,
    /// A terminator returns a value typed over the parameters that the body
    /// computed, no entry value passed through.
    pub computed_result: bool,
}

impl<K: Hash + Eq> SymbolicReads<K> {
    /// The reads of a body whose entry values typed over its parameters
    /// are `entries`, before its walk.
    pub fn of(entries: impl IntoIterator<Item = K>) -> Self
    where
        K: Copy,
    {
        Self {
            entries: entries.into_iter().map(|entry| (entry, entry)).collect(),
            binders: BTreeSet::new(),
            read_params: HashSet::new(),
            computed_result: false,
        }
    }

    /// What the pin's splice of the body holds for rebinding its
    /// compile-time parameters, per parameter: one for each binder the body
    /// reads, named by the type of a value it reads or by a compile-time
    /// value an operation carries (a `comptime assert`'s condition, a
    /// constant, a fast-math flag); one for each entry parameter so typed
    /// that an operation of the body reads, beside its terminator; and one
    /// when its terminator returns such a value it computed, not an entry
    /// parameter it passes through. Building an initializer's result
    /// through its `out self` only reads the value it stores, as upstream's
    /// initializer returns the value it builds. A rule read off the pin's
    /// prices of program-defined twins whose upstream operation is not yet
    /// known.
    ///
    /// Over `[dt: DType]`, `return a` costs one more at the pin than its
    /// `Float64` twin, `pop.neg` of `a` three, `pop.mul` of `a` and `b`
    /// four (an unused third parameter nothing), and `pop.cmp` of `a` and
    /// `b` to a `Scalar[DType.bool]` three; each over `[dt, w: SIMDLength]`
    /// one more, as `SIMD`'s own members cost; the `builtin` initializer of
    /// a `@__transparent_wrapper` `GW[dt: DType]` over a `Scalar[dt]` one
    /// more than its `Float64` twin, its twin storing a `!kgen.simd` of two
    /// binders two more; a `nodebug` body over `[k: Int, j: Int, l: Int]`
    /// asserting on each three more than over `[k]`; and `SIMD.fma`, whose
    /// `pop.fma` carries its `flag` binder, one more than over `dt` and `w`
    /// alone.
    pub fn rebinds(&self) -> usize {
        self.binders.len() + self.read_params.len() + usize::from(self.computed_result)
    }
}

/// What raising costs a body with no raise out of it at the pin.
///
/// `pass` in a raising body holds two operations more there than in a
/// non-raising one.
const RAISES_COST: usize = 2;

/// What the `VariadicPack` a call builds over its elements' references
/// costs at the pin.
///
/// `s += g()` over a `@no_inline` `g[*Ts:
/// Writable](*xs: *Ts)` that reads its pack holds three operations there
/// beside the call and the add.
const VARIADIC_PACK_COST: usize = 3;

/// What a `VariadicPack` holding an element costs at the pin beyond an
/// empty one, beside the elements' references.
///
/// `s += g(x)` holds six
/// operations more there than `s += g()`, four of them `x`'s temporary,
/// and each further element four more.
const PACK_ELEMENTS_COST: usize = 2;

/// What the `VariadicList` a call builds costs at the pin beyond the
/// operations its constructor's body holds here.
///
/// `s += g()` over a
/// `@no_inline` `g(*xs: Int)` that reads its list holds fourteen
/// operations there beside the call and the add, a null reference
/// constant and thirteen of the inlined `VariadicList.__init__`, where
/// that body holds five here.
const VARIADIC_LIST_COST: usize = 8;

/// What the temporary upstream's caller passes an owned (`var`) argument
/// in costs at the pin beside the argument's value.
///
/// The argument is `owned_in_mem` until `LowerArgConventions`, and the
/// temporary is its allocation, the store
/// of the value, and its lifetime start and end. `s += take(x)` over a
/// `@no_inline` `take(var a: Int)` holds six operations there, the call,
/// the add, and these four, copied or moved (`take(y^)`) alike, and
/// `s += take2(x, x)` ten.
const OWNED_TEMPORARY_COST: usize = 2 + LIFETIME_START_COST + LIFETIME_END_COST;

/// What the pin's uncleaned `splice` holds beyond its instructions here
/// and its surcharge.
///
/// It depends on whether a `trigger` splice, one with a surcharge or a
/// constant, shares the body, read off the pin's prices of the first
/// `InlineParametric` round (first matching rule):
///
/// - a `None`-returning callee's one (`c11(x)` over a `pass` body);
/// - one with a surcharge one (`x * x`, `ceq1(x, x)`);
/// - one otherwise leaving an operation nothing (`~b`, `a & b`, `bcmp(a,
///   b)` over a concrete `Bool`);
/// - one building a register-passable initializer result that stays a
///   `!kgen.struct` one (`V(x)`, not a `@__transparent_wrapper`);
/// - a pure forward, which leaves nothing and returns a value it was
///   handed (`W(x)`, `Bool(mlir_value=..)`, `b.__bool__()`), one, or
///   nothing beside a `trigger` (`sinkf(W(x).v)` then `sinkf(x * x)` costs
///   what `sinkf(x * x)` beside a further splice does).
fn splice_weight<R>(splice: &FreshSplice<R>, trigger: bool) -> usize {
    if splice.returns_none || splice.surcharge > 0 {
        1
    } else if splice.leaves_operation {
        0
    } else {
        usize::from(splice.opaque_result || !trigger)
    }
}

/// How many of the `true` and `false` flags a raising body's exits return
/// stay at the pin, beside the `raises` out of its body, `exits` of them
/// each ending one arm of a two-armed `if` of the body's own block whose
/// other arm yields.
///
/// Upstream's raise out of a function is `hlcf.return %true` and its
/// normal return `hlcf.return %false`. `HoistConditionalReturn` moves the
/// code after an `if` whose one arm raises into its other, yielding arm,
/// which the function's own return then ends; the `if` yields the flag,
/// and `IfYieldSelect` folds a two-armed one yielding `true` and `false`
/// to its condition. When each raise ends an arm of such an `if` directly
/// in the body, the innermost one folds and the rest yield `true` beside
/// an inner condition, so one flag stays for two or more and none for
/// one. A raise anywhere else keeps both.
const fn exit_flags(exits: usize, raises: usize) -> usize {
    match exits {
        _ if exits != raises => 2,
        0 | 1 => 0,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use mojito_ast::ast::Dtype;
    use mojito_ast::lang_items::LangItem;

    use super::*;
    use crate::kgen::param::aggregate::StructAttr;
    use crate::kgen::types::SimdType;
    use crate::mojito::IndexType;
    use crate::named_types;
    use crate::registered_context;
    use crate::samples::{applied, frozen, plain};
    use crate::types::PayloadTyArg;

    /// A value is one price in a scope, whatever type each constant of it has.
    /// An `index` is another attribute, so another price.
    #[test]
    fn a_value_has_one_price_key_at_every_type() {
        let ctx = &registered_context();
        let types = [
            named_types::int(ctx),
            SimdType::scalar(ctx, Dtype::Int),
            IndexType::get(ctx).into(),
        ];
        let [int, storage, index] = types.map(|ty| {
            let constant = Constant::of_value(ctx, ty, ParamKey::int(ctx, 3));
            constant_key(ctx, &constant)
        });
        assert_eq!(int, storage);
        assert_ne!(int, index);
        let four = Constant::of_value(ctx, types[0], ParamKey::int(ctx, 4));
        assert_ne!(int, constant_key(ctx, &four));
    }

    /// A literal is priced by the number or the text its type holds, and a text
    /// is one price as a `StringLiteral` and as the `String` it materializes to.
    #[test]
    fn a_literal_has_its_own_price_key() {
        let ctx = &registered_context();
        let price = |key: ParamKey| constant_key(ctx, &Constant::of_value(ctx, key.ty(ctx), key));
        let int = |value: i64| ParamKey::int_literal(ctx, &value.into());
        assert_ne!(price(int(3)), price(int(4)));
        let float = |value: f64| ParamKey::float_literal(ctx, &value.into());
        assert_ne!(price(float(2.5)), price(float(0.5)));
        let text = ParamKey::string_literal(ctx, "a");
        assert_ne!(price(text), price(ParamKey::string_literal(ctx, "b")));
        let string = plain(ctx, LangItem::String.linked());
        assert_eq!(price(text), price(text.retyped(ctx, string)));
    }

    /// A struct is one price at every type of its symbol, and one with other fields
    /// or of another symbol another. A `Tuple` has the price of its storage.
    #[test]
    fn an_aggregate_is_priced_by_its_parts() {
        let ctx = &registered_context();
        let price = |key: ParamKey| constant_key(ctx, &Constant::of_value(ctx, key.ty(ctx), key));
        let int = |value| ParamKey::int(ctx, value);
        let boxed = frozen(ctx, "Box", vec![("v", int(1))]);
        let int_type = PayloadTyArg::Ty(named_types::int(ctx));
        let typed = boxed.retyped(ctx, applied(ctx, "Box", vec![int_type.clone()]));
        assert_eq!(price(boxed), price(typed));
        assert_ne!(price(boxed), price(frozen(ctx, "Box", vec![("v", int(2))])));
        assert_ne!(
            price(boxed),
            price(frozen(ctx, "Case", vec![("v", int(1))]))
        );
        let storage = StructAttr::get(ctx, vec![int(1)]);
        let tuple = applied(ctx, LangItem::Tuple.linked(), vec![int_type]);
        assert_eq!(price(storage), price(storage.retyped(ctx, tuple)));
    }
}
