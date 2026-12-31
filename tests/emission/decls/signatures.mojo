# RUN: mojito import-mojo %s | FileCheck %s

# What a declaration's generator holds of its signature. Each `def` and each
# method is one, a method named by its struct.


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "P.get"
@fieldwise_init
struct P:
    var x: Int

    def get(self) -> Int:
        return self.x


# A method that declares the type of its `self` signs it. Any other method
# signs `Self`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Held.touch"
# CHECK-SAME: kgen.func <builtin.function <(lit.ref <lit.struct <"Held" [Ty(kgen.param <Binder<<"Held.touch", 0, "U">
# CHECK-SAME: <[<"self", PosOrKw, NotVararg, Absent>] {}>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Held.stay"
# CHECK-SAME: kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>)
struct Held[T: AnyType]:
    @__allow_legacy_custom_self_type
    def touch[U: AnyType](self: Held[U]):
        pass

    def stay(self):
        pass


# A parameter's type and its converted default are the generator's.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "f"
# CHECK-SAME: kgen.dtype_constant <uint>{{.*}} -> (kgen.none )>, <[Unspelled]
# CHECK-SAME: <[<"x", PosOrKw, NotVararg, Argument(Int("3"))>] {}>
# CHECK-SAME: functionType: builtin.type builtin.function <(lit.ref <lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <uint>
def f(x: UInt = 3):
    pass


# Two parameters spelled `x: T` have types apart: each names its own
# declaration's `T`, with that `T`'s bounds.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "keep_any"
# CHECK-SAME: functionType: builtin.type builtin.function <(lit.ref <kgen.param <Binder<<"keep_any", 0, "T"> ["AnyType"]; ; >>
def keep_any[T: AnyType](x: T):
    pass


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "keep_copyable"
# CHECK-SAME: functionType: builtin.type builtin.function <(lit.ref <kgen.param <Binder<<"keep_copyable", 0, "T"> ["Copyable"]; ; >>
def keep_copyable[T: Copyable](x: T):
    pass


# The wrapper of a default a struct inherits is `nodebug` (2). The default,
# and the method a struct spells in its place, are `automatic` (0).
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Defaults.m"
# CHECK-SAME: inlineLevel: builtin.integer <0: i32>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Inherits.m"
# CHECK-SAME: inlineLevel: builtin.integer <2: i32>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Spells.m$ov$"
# CHECK-SAME: inlineLevel: builtin.integer <0: i32>
trait Defaults:
    def m(self) -> Int:
        return 7


struct Inherits(Defaults):
    var v: Int


struct Spells(Defaults):
    var v: Int

    def m(self) -> Int:
        return self.v


# A trait's default takes its decorator's level, `always` (1) or `never` (4),
# and its wrapper is `nodebug` still.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Decorated.m"
# CHECK-SAME: inlineLevel: builtin.integer <1: i32>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Decorated.n"
# CHECK-SAME: inlineLevel: builtin.integer <4: i32>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Conforms.m"
# CHECK-SAME: inlineLevel: builtin.integer <2: i32>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Conforms.n"
# CHECK-SAME: inlineLevel: builtin.integer <2: i32>
trait Decorated:
    @always_inline
    def m(self) -> Int:
        return 7

    @no_inline
    def n(self) -> Int:
        return 8


struct Conforms(Decorated):
    var v: Int


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "always"
# CHECK-SAME: inlineLevel: builtin.integer <1: i32>
@inline(.always)
def always() -> Int:
    return 1


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nodebug"
# CHECK-SAME: inlineLevel: builtin.integer <2: i32>
@inline(.nodebug)
def nodebug() -> Int:
    return 2


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "never"
# CHECK-SAME: inlineLevel: builtin.integer <4: i32>
@inline(InlineLevel.never)
def never() -> Int:
    return 3


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "automatic"
# CHECK-SAME: inlineLevel: builtin.integer <0: i32>
@inline(.automatic)
def automatic() -> Int:
    return 4


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Static.m"
# CHECK-SAME: inlineLevel: builtin.integer <4: i32>
struct Static:
    @inline(.never)
    @staticmethod
    def m() -> Int:
        return 5


# A keyword collector is a `KwVararg` argument of the element type, owned, and
# the body receives the `StringDict` of that same element, a method's after
# its receiver.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "collect"
# CHECK-SAME: <(kgen.param <Binder<<"collect", 0, "T"> [[BOUNDS:\["Copyable", "Movable", "Deinitable"\]]]; ; >>) -> (kgen.none )>, <[OwnedInMem]
# CHECK-SAME: <[<"", PosOrKw, KwVararg, Absent>] {}>
# CHECK-SAME: functionType: builtin.type builtin.function <(lit.ref <lit.struct <"StringDict" [Ty(kgen.param <Binder<<"collect", 0, "T"> [[BOUNDS]]; ; >>)]>
def collect[T: Copyable & Movable & Deinitable](var **options: T):
    pass


# A positional pack is an owned `PosVararg` argument.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "pack"
# CHECK-SAME: -> (kgen.none )>, <[OwnedInMem]
# CHECK-SAME: <[<"", PosOrKw, PosVararg, Absent>] {}>
def pack[*Ts: Movable](var *args: *Ts):
    pass


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Relay.collect"
# CHECK-SAME: <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, kgen.param <Binder<<"Relay.collect", 0, "T"> [[BOUNDS:\["Copyable", "Movable", "Deinitable"\]]]; ; >>) -> (kgen.none )>, <[Unspelled, OwnedInMem]
# CHECK-SAME: <[<"self", PosOrKw, NotVararg, Absent>, <"", PosOrKw, KwVararg, Absent>] {}>
# CHECK-SAME: functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Relay" []>{{.*}}, lit.ref <lit.struct <"StringDict" [Ty(kgen.param <Binder<<"Relay.collect", 0, "T"> [[BOUNDS]]; ; >>)]>
struct Relay:
    def collect[T: Copyable & Movable & Deinitable](self, var **options: T):
        pass


# A signature says what a `def` returns, whether it raises, and whether what it
# returns is a reference: the two flags of a function type. A raising one's
# error slot is its last argument.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "returns_a_value"
# CHECK-SAME: builtin.function <() -> (lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <int>{{.*}}]>)>, <[], <false, false>,
def returns_a_value() -> Int:
    return 1


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "returns_nothing"
# CHECK-SAME: builtin.function <() -> (kgen.none )>, <[], <false, false>,
def returns_nothing():
    pass


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "raises_an_error"
# CHECK-SAME: builtin.function <(lit.struct <"Error" []>) -> (kgen.none )>, <[ByrefError], <true, false>,
# CHECK-SAME: <[<"__error__", Implicit, NotVararg, Absent>] {}>
def raises_an_error() raises:
    raise Error("boom")


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Lender.get"
# CHECK-SAME: kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, kgen.param_decl_ref <"Lender.get", 1, "$self_is_origin"> : {{.*}}) -> (lit.ref <lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <int>{{.*}}]>, lit.origin_field <kgen.param_decl_ref <"Lender.get", 1, "$self_is_origin"> : {{.*}}, "value"> : {{.*}})>, <[Ref], <false, true>,
struct Lender:
    var value: Int

    def get(ref self) -> ref[self.value] Int:
        return self.value


# A borrowed pack of a template is the pack of its parameter, not one call's
# element types.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "borrowed_pack"
# CHECK-SAME: builtin.function <(kgen.param <Binder<<"borrowed_pack", 2, "*Types"> ["Copyable"]; ; >>) -> {{.*}}>, <[Unspelled], <false, false>,
# CHECK-SAME: <[<"", PosOrKw, PosVararg, Absent>] {}>
# CHECK-SAME: functionType: builtin.type builtin.function <(lit.ref <lit.struct <"VariadicPack" [{{.*}}Ty(kgen.param <Binder<<"borrowed_pack", 2, "*Types"> ["Copyable"]; ; >>)
def borrowed_pack[*Types: Copyable](*args: *Types) -> Int:
    return len(args)


# A trait's default is a member of its trait, whose `Self` is the trait's
# `_Self` binder in its receiver and its parameters alike.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Scaled.scaled"
# CHECK: ^{{.*}}({{[a-z0-9_]+}}: lit.ref <kgen.param <Binder<<"Scaled", 0, "_Self"> ["Scaled"]; ; >>{{.*}}, {{[a-z0-9_]+}}: lit.ref <kgen.param <Binder<<"Scaled", 0, "_Self"> ["Scaled"]; ; >>
trait Scaled:
    def factor(self) -> Int:
        ...

    def scaled(self, other: Self, k: Int = 2) -> Int:
        var doubled = self.factor() * k
        return doubled + other.factor()


# The conformer's method is one call of its trait's member on its receiver.
# It holds none of the default's body, as upstream's
# `synthesizeDefaultTraitMethodWrapper` builds it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Plain.factor"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Plain.scaled"
# CHECK-NOT: lit.var_decl
# CHECK-NOT: kgen.call
# CHECK: [[RESULT:[a-z0-9_]+]] = kgen.call ({{[^)]*}}) [] [callee: kgen.func_symbol <"Scaled.scaled"
# CHECK-NEXT: hlcf.return [[RESULT]]
@fieldwise_init
struct Plain(Scaled):
    var x: Int

    def factor(self) -> Int:
        return self.x


# A generator that yields a function has a generator of no parameters over the
# function for its body, where a generic function's body is the function.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "yields_a_function"
# CHECK-SAME: <1: index>]> : lit.struct <"SIMDLength" []>)]>], kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Thin
def yields_a_function[G: __generator_type[n: Int] def() thin -> None]():
    pass


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "is_a_function"
# CHECK-SAME: <1: index>]> : lit.struct <"SIMDLength" []>)]>], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Thin
def is_a_function[F: def[n: Int]() thin -> None]():
    pass
