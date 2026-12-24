# RUN: mojito emit-mir %s | mojito opt -elaborate-generators | FileCheck %s

# Upstream's `LowerArgConventions` lowers an owned argument to a register only
# up to `mem-to-reg-size-limit`, 256 bytes. No `print` here: a case at this
# point elaborates all that its `main` reaches.


@fieldwise_init
struct Big(TrivialRegisterPassable):
    var v: SIMD[DType.float64, 64]
    var n: Int


@fieldwise_init
struct Small(TrivialRegisterPassable):
    var a: Int
    var n: Int


# The 520 bytes of a `Big` stay behind the argument's pointer.
# CHECK-LABEL: kgen.func {{.*}}mojito_symbol: builtin.string "big"
# CHECK: ^{{[a-z0-9]+}}([[ARGUMENT:[a-z0-9_]+]]: kgen.pointer <lit.struct <"Big" []>
# CHECK-NOT: pop.stack_allocation
# CHECK: [[FIELD:[a-z0-9_]+]] = kgen.struct_gep ([[ARGUMENT]]) [] [index: builtin.integer <1: i64>]
# CHECK-NOT: pop.stack_allocation
# CHECK: pop.load ([[FIELD]])
# CHECK-NOT: pop.stack_allocation
@no_inline
def big(var b: Big) -> Int:
    b.n += 1
    return b.n


# The 16 bytes of a `Small` are the value.
# CHECK-LABEL: kgen.func {{.*}}mojito_symbol: builtin.string "small"
# CHECK: ^{{[a-z0-9]+}}({{[a-z0-9_]+}}: lit.struct <"Small" []>)
@no_inline
def small(var s: Small) -> Int:
    return s.n + 1


@fieldwise_init
struct Pt(Copyable, Movable):
    var x: Int
    var y: Int


# A memory-only argument stays behind its pointer whatever its size.
# CHECK-LABEL: kgen.func {{.*}}mojito_symbol: builtin.string "memory_only"
# CHECK: ^{{[a-z0-9]+}}([[ARGUMENT:[a-z0-9_]+]]: kgen.pointer <lit.struct <"Pt" []>
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = kgen.struct_gep ([[ARGUMENT]]) [] [index: builtin.integer <0: i64>]
# CHECK-NEXT: pop.load ([[FIELD]])
# CHECK-NOT: pop.stack_allocation
@no_inline
def memory_only(var p: Pt) -> Int:
    return p.x


# The caller passes a temporary of its own.
# CHECK-LABEL: kgen.func {{.*}}mojito_symbol: builtin.string "main"
# CHECK: [[SLOT:[a-z0-9_]+]] = pop.stack_allocation {{.*}}-> (kgen.pointer <lit.struct <"Big" []>
# CHECK: [[ADDRESS:[a-z0-9_]+]] = mojito.pointer_convert ([[SLOT]])
# CHECK: kgen.call ([[ADDRESS]]) [] [callee: kgen.func_symbol <"big"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"small"
# CHECK: [[SLOT:[a-z0-9_]+]] = pop.stack_allocation {{.*}}-> (kgen.pointer <lit.struct <"Pt" []>
# CHECK: [[ADDRESS:[a-z0-9_]+]] = mojito.pointer_convert ([[SLOT]])
# CHECK: kgen.call ([[ADDRESS]]) [] [callee: kgen.func_symbol <"memory_only"
def main():
    _ = big(Big(SIMD[DType.float64, 64](1.0), 41)) + small(Small(1, 2))
    var p = Pt(1, 2)
    _ = memory_only(p.copy()) + p.y
