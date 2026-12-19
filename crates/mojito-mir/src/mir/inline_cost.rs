//! What the inliners' price of a callee decides from a type, a constant,
//! or a count: upstream's `getNumOperations`, calibrated against the pin.
//!
//! Both copies of the price, MIR's (`mojito_analysis`'s `inline_cost`) and
//! the dialects' (`transforms::inline_cost` over a `kgen.func` or a
//! `kgen.generator`), walk their own body form and ask these the same
//! questions, so a callee costs the same on either.

use super::{Const, Signature};
use mojito_types::types::{
    ArraySize, Ty, TyKind, is_operand_verification_message, variadic_list_element,
};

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

/// What raising costs a body with no raise out of it at the pin.
///
/// `pass` in a raising body holds two operations more there than in a
/// non-raising one.
pub const RAISES_COST: usize = 2;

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

/// What the `VariadicPack` a call builds over its elements' references
/// costs at the pin.
///
/// `s += g()` over a `@no_inline` `g[*Ts:
/// Writable](*xs: *Ts)` that reads its pack holds three operations there
/// beside the call and the add.
pub const VARIADIC_PACK_COST: usize = 3;

/// What a `VariadicPack` holding an element costs at the pin beyond an
/// empty one, beside the elements' references.
///
/// `s += g(x)` holds six
/// operations more there than `s += g()`, four of them `x`'s temporary,
/// and each further element four more.
pub const PACK_ELEMENTS_COST: usize = 2;

/// What the `VariadicList` a call builds costs at the pin beyond the
/// operations its constructor's body holds here.
///
/// `s += g()` over a
/// `@no_inline` `g(*xs: Int)` that reads its list holds fourteen
/// operations there beside the call and the add, a null reference
/// constant and thirteen of the inlined `VariadicList.__init__`, where
/// that body holds five here.
pub const VARIADIC_LIST_COST: usize = 8;

/// What the temporary upstream's caller passes an owned (`var`) argument
/// in costs at the pin beside the argument's value.
///
/// The argument is `owned_in_mem` until `LowerArgConventions`, and the
/// temporary is its allocation, the store
/// of the value, and its lifetime start and end. `s += take(x)` over a
/// `@no_inline` `take(var a: Int)` holds six operations there, the call,
/// the add, and these four, copied or moved (`take(y^)`) alike, and
/// `s += take2(x, x)` ten.
pub const OWNED_TEMPORARY_COST: usize = 2 + LIFETIME_START_COST + LIFETIME_END_COST;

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

/// The key a price counts the constant `k` by: each value once in a scope,
/// however many operations materialize it.
pub fn constant_key(k: &Const) -> String {
    format!("{k:?}")
}

/// What the struct creation a value of `ty` comes from costs.
///
/// A `VariadicList` costs [`VARIADIC_LIST_COST`], a `VariadicPack`
/// [`VARIADIC_PACK_COST`] and [`PACK_ELEMENTS_COST`] more when it holds an
/// element, a value upstream's `LowerLIT` replaces by its one field
/// (`flattened`) nothing, and any other one.
pub fn struct_create_cost(ty: &Ty, flattened: bool) -> usize {
    if variadic_list_element(ty.kind()).is_some() {
        return VARIADIC_LIST_COST;
    }
    match ty.kind() {
        TyKind::LitRefPack { elements, .. } if elements.is_empty() => VARIADIC_PACK_COST,
        TyKind::LitRefPack { .. } => VARIADIC_PACK_COST + PACK_ELEMENTS_COST,
        _ if flattened => 0,
        _ => 1,
    }
}

/// Whether a value of `ty` is an address: a `!kgen.pointer` or a
/// `!lit.ref`, which a call passes as the address it holds.
pub fn is_address(ty: &Ty) -> bool {
    matches!(ty.kind(), TyKind::KgenPointer { .. } | TyKind::Ref(_))
}

/// Whether `ty` addresses a zero-size `!pop.array` of references, the
/// array an empty `VariadicList` is built over, which upstream passes as a
/// null reference.
pub fn empty_reference_array(ty: &Ty) -> bool {
    matches!(ty.kind(), TyKind::KgenPointer { element, .. }
        if matches!(element.kind(), TyKind::PopArray { size: ArraySize::Known(0), element }
            if matches!(element.kind(), TyKind::Ref(_))))
}

/// What the temporary of an owned operand of `ty` costs once elaborated.
///
/// `in_place` says the operand is a call's memory-only result, which that
/// call writes in place. It costs nothing for an address, which is the temporary
/// itself, nor for a `register_passable` value, which
/// `LowerArgConventions` passes as the value.
pub fn owned_temporary_cost(ty: Option<&Ty>, register_passable: bool, in_place: bool) -> usize {
    if ty.is_some_and(is_address) || register_passable {
        0
    } else {
        OWNED_TEMPORARY_COST - usize::from(in_place)
    }
}

/// Whether a callee of `signature` returns a value, a reference to a
/// `None` among them, rather than `None` by value.
///
/// Before elaboration such a body costs one less: the pin counts `return
/// x` one below `pass`.
pub fn returns_value(signature: Signature) -> bool {
    signature.returns_reference() || !matches!(signature.ret_ty().kind(), TyKind::None)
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
pub fn closed_condition(value: &Const) -> bool {
    match value {
        Const::Bool(holds) => *holds,
        Const::Param(condition) => condition.is_closed() && condition.as_bool() != Some(false),
        _ => false,
    }
}

/// Whether the `kgen.param.assert` condition `value` still names a
/// parameter.
///
/// No fold reaches such a condition before elaboration, and the pin's body
/// holds it as an operation, cleaned or not (`comptime assert k < 3` and
/// `comptime assert k < 4` in a generic `M[k]` cost one more than the
/// first alone).
pub fn open_condition(value: &Const) -> bool {
    matches!(value, Const::Param(condition) if !condition.is_closed())
}

/// Whether an assertion carrying `message` stands for a `pop` operation's
/// verifier, no operation at the pin ([`is_operand_verification_message`]).
pub fn verifier_assert(message: Option<&Const>) -> bool {
    matches!(message, Some(Const::Str(message)) if is_operand_verification_message(message))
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
