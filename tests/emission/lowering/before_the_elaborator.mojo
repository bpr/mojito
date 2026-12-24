# RUN: mojito emit-mir %s | FileCheck %s
# RUN: mojito emit-mir %s | mojito opt -elaborate-generators | FileCheck %s --check-prefix=CONCRETE

# What `lower-lit` closes before the elaborator: the slots, moves, and place
# steps of a body, generic ones included, as upstream's `LowerLIT` lowers
# each. No body here keeps a slot (`lit.var_decl`, `lifetimes/` has them).


# The spliced `ref` overload of `rebind` rebinds the reference to its target's
# referent.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "bump"
# CHECK-NOT: lit.var_decl
# CHECK: kgen.rebind ({{.*}}) [] []: <(lit.ref <kgen.param <{{.*}}) -> (lit.ref <lit.struct <"SIMD"
# CHECK-NOT: lit.var_decl
def bump[T: Copyable](mut x: T):
    rebind[Int](x) += 1


# A `field_ref` at a parameter index is a `kgen.struct_gep` at that parameter.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "total"
# CHECK-NOT: lit.var_decl
# CHECK: kgen.struct_gep ({{.*}}) [] [index: kgen.param_expr <{{.*}}$comptime_for@
# CHECK-NOT: lit.var_decl
def total[T: AnyType](x: T) -> Int:
    comptime r = reflect[T]
    var sum = 0
    comptime for i in range(r.field_count()):
        sum += rebind[Int](r.field_ref[i](x))
    return sum


@fieldwise_init
struct P(Copyable):
    var x: Int
    var y: Int


# A move of a symbolic type is the slot's load and a move of the value. Each
# instance calls the `__moveinit__` its type names (`Loud`'s), or reads the
# value when it names none (`Int`'s), so no concrete body holds a move.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Holder.__init__"
# CHECK-NOT: lit.var_decl
# CHECK: [[VALUE:[a-z0-9_]+]] = pop.load (
# CHECK-NEXT: [[MOVED:[a-z0-9_]+]] = mojito.value_move ([[VALUE]])
# CHECK: pop.store ([[MOVED]], {{.*}})
# CHECK-NOT: lit.var_decl
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "relay"
# CHECK-NOT: lit.var_decl
# CHECK: [[VALUE:[a-z0-9_]+]] = pop.load (
# CHECK-NEXT: [[MOVED:[a-z0-9_]+]] = mojito.value_move ([[VALUE]])
# CHECK-NEXT: [[MOVED_AGAIN:[a-z0-9_]+]] = mojito.value_move ([[MOVED]])
# CHECK-NEXT: hlcf.return [[MOVED_AGAIN]]
# CONCRETE-NOT: mojito.value_move
# CONCRETE: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Loud.__moveinit__"
# CONCRETE-NOT: mojito.value_move
struct Loud(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __init__(out self, *, deinit move: Self):
        print("move")
        self.n = move.n


struct Holder[T: Movable & Deinitable]:
    var v: Self.T

    def __init__(out self, var v: Self.T):
        self.v = v^


def relay[T: Movable & Deinitable](var x: T) -> T:
    var y = x^
    return y^


# A pack element at a `comptime for` variable (the inlined
# `Tuple.__copyinit__`'s `self.storage[i]`) or of a pack still open is a
# `kgen.struct_gep` at that index, as upstream's `lit.ref.pack.get` takes its
# index.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "first_of"
# CHECK-NOT: lit.var_decl
# CHECK: kgen.struct_gep ({{.*}}) [] [index: builtin.integer <0: i64>]
# CHECK-NOT: lit.var_decl
def first_of[*Ts: Writable & Movable](other: Tuple[*Ts]) -> String:
    return String(other[0])


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "pack_elements"
# CHECK-NOT: lit.var_decl
# CHECK: kgen.struct_gep ({{.*}}) [] [index: kgen.param_expr <{{.*}}$comptime_for@std/builtin/tuple.mojo
# CHECK-NOT: lit.var_decl
def pack_elements():
    var t: Tuple[Int, Bool] = (7, True)
    var u = t
    print(u[0], t[1], first_of(t))


struct M(Copyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    @no_inline
    def show(self):
        print(self.v)


# `M(copy=a).show()` at `a`'s last use binds no receiver temporary and runs no
# copy: the method reads `a`'s own allocation.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copy_receiver_is_lent"
# CHECK-NOT: lit.var_decl
# CHECK-NOT: mojito.value_copy
# CHECK: kgen.call ({{.*}}, [[NEW:[a-z0-9_]+]]) [] [callee: kgen.func_symbol <"M.__init__"
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = pop.load ([[NEW]])
# CHECK: pop.store ([[VALUE]], [[A:[a-z0-9_]+]])
# CHECK-NEXT: [[RECEIVER:[a-z0-9_]+]] = mojito.pointer_convert ([[A]])
# CHECK-NEXT: kgen.call ([[RECEIVER]]) [] [callee: kgen.func_symbol <"M.show"
def copy_receiver_is_lent():
    var a = M(1)
    M(copy=a).show()


# `VariadicList`'s `__unsafe_is_trivially_deinitable` is `not Self.is_owned`,
# so the list a call builds for a read `*xs` collector is destroyed nowhere,
# as the pin's `CheckLifetimes` calls no destructor there, and an owned
# collector's is destroyed in its callee.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "read_collector"
# CHECK-NOT: "VariadicList.__deinit__"
def read_collector(*xs: String) -> Int:
    return len(xs)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "owned_collector"
# CHECK: "VariadicList.__deinit__"
def owned_collector(var *xs: String) -> Int:
    return len(xs)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "collector_calls"
# CHECK-NOT: "VariadicList.__deinit__"
# CHECK-NOT: mojito.drop_reg
def collector_calls():
    print(read_collector("a", "b"))
    print(owned_collector(String("c")))


# `input(prompt)` binds its `String` as a `read` parameter does: the call
# takes the address the caller passed, and nothing loads through it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "ask"
# CHECK: ^{{.*}}([[PROMPT:[a-z0-9_]+]]: kgen.pointer <
# CHECK-NOT: pop.load ([[PROMPT]])
# CHECK: [[ARGUMENT:[a-z0-9_]+]] = mojito.pointer_convert ([[PROMPT]])
# CHECK-NOT: pop.load ([[ARGUMENT]])
# CHECK: kgen.call ([[ARGUMENT]], {{.*}}) [] [callee: kgen.func_symbol <"__module$std$io$io$input"
# CHECK-NOT: pop.load ([[PROMPT]])
# CHECK-NOT: pop.load ([[ARGUMENT]])
def ask(prompt: String) raises -> String:
    return input(prompt)


# A union payload at a parameter index is a `pop.variant_bitcast` at it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Token._unsafe_get_union_payload"
# CHECK-NOT: lit.var_decl
# CHECK: pop.variant_bitcast ({{.*}}) [] [index: kgen.param_expr <{{.*}}DeclRef(<"Token._unsafe_get_union_payload",
union Token(Copyable):
    case eof()
    case integer(Int)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "main"
# CHECK-NOT: lit.var_decl
def main() raises:
    var v = 3
    bump(v)
    print(v, total(P(1, 2)))
    _ = Token.integer(4)
    var h = Holder(Loud(1))
    print(h.v.n, relay(2))
    pack_elements()
    copy_receiver_is_lent()
    collector_calls()
    if v > 100:
        print(ask(String("? ")))
