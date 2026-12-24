# RUN: mojito import-mojo %s | FileCheck %s

# What a declaration's generator holds of its signature. Each `def` and each
# method is one, a method named by its struct.


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "P.get"
@fieldwise_init
struct P:
    var x: Int

    def get(self) -> Int:
        return self.x


# A parameter's type and its converted default are the generator's.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "f"
# CHECK-SAME: Dtype(uint){{.*}} -> (kgen.none )>, <[Unspelled]
# CHECK-SAME: <[<"x", PosOrKw, NotVararg, Argument(Int("3"))>] {}>
# CHECK-SAME: functionType: builtin.type builtin.function <(lit.ref <lit.struct <"SIMD" [{{.*}}Dtype(uint)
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
# CHECK-SAME: <(kgen.param <SelfType>, kgen.param <Binder<<"Relay.collect", 0, "T"> [[BOUNDS:\["Copyable", "Movable", "Deinitable"\]]]; ; >>) -> (kgen.none )>, <[Unspelled, OwnedInMem]
# CHECK-SAME: <[<"self", PosOrKw, NotVararg, Absent>, <"", PosOrKw, KwVararg, Absent>] {}>
# CHECK-SAME: functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Relay" []>{{.*}}, lit.ref <lit.struct <"StringDict" [Ty(kgen.param <Binder<<"Relay.collect", 0, "T"> [[BOUNDS]]; ; >>)]>
struct Relay:
    def collect[T: Copyable & Movable & Deinitable](self, var **options: T):
        pass
