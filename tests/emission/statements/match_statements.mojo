# RUN: mojito import-mojo %s | FileCheck %s

# A `match` is emitted from the commands each `case` compiled to, as upstream's
# `emitCases` and `emitCaseCluster` emit it.


enum Side:
    case left
    case right
    case top


union Slot:
    case empty()
    case full(Int)


def note(n: Int):
    pass


# A lone case that only binds needs no op of its own.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "binds"
# CHECK-NOT: hlcf.match (
# CHECK: hlcf.return
# CHECK-NEXT: }
def binds(x: Int) -> Int:
    match x:
        case n:
            return n


# A list is one `hlcf.match`, its `else` first. Each `|` is an inner one, whose
# alternatives complete to what follows it and whose `else` advances the case,
# as a failed guard does.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "tested"
# CHECK: hlcf.match (
# CHECK: hlcf.yield ()
# CHECK: hlcf.match (
# CHECK: hlcf.match_next ()
# CHECK: "SIMD.__eq__"
# CHECK-NEXT: hlcf.if (
# CHECK: hlcf.yield ()
# CHECK: hlcf.match_next ()
# CHECK: hlcf.match_complete ()
# CHECK-NEXT: }
# CHECK: "SIMD.__eq__"
# CHECK-NEXT: hlcf.if (
# CHECK: hlcf.yield ()
# CHECK: hlcf.match_next ()
# CHECK: hlcf.match_complete ()
# CHECK-NEXT: }
# CHECK: kgen.func_symbol <"note"
# CHECK: hlcf.match_complete ()
# CHECK-NEXT: }
# CHECK: "SIMD.__gt__$ov$Self"
# CHECK-NEXT: hlcf.if (
# CHECK: hlcf.yield ()
# CHECK: hlcf.match_next ()
# CHECK: kgen.func_symbol <"note"
# CHECK: hlcf.match_complete ()
# CHECK-NEXT: }
# CHECK-NOT: hlcf.match
def tested(x: Int, y: Int):
    match x:
        case 1 | 2:
            note(x)
        case n if n > y:
            note(n)


# Cases sharing a leading test are one `hlcf.if` over the discriminant, read
# once, and the last is its `else`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "clustered"
# CHECK: [[TAG:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$tag
# CHECK-NOT: lit.var_decl
# CHECK-NOT: hlcf.match (
# CHECK: kgen.func_symbol <"Side._get_sum_discriminant"
# CHECK-NEXT: lit.ref_store ({{.*}}, [[TAG]])
# CHECK-NOT: kgen.func_symbol <"Side._get_sum_discriminant"
# CHECK: lit.ref_load ([[TAG]])
# CHECK: hlcf.if (
# CHECK-NOT: kgen.func_symbol <"Side._get_sum_discriminant"
# CHECK: lit.ref_load ([[TAG]])
# CHECK: hlcf.if_elifcond_yield (
# CHECK-NOT: hlcf.match (
# CHECK: hlcf.unreachable ()
# CHECK-NEXT: }
def clustered(s: Side) -> Int:
    match s:
        case .left:
            return 1
        case .right:
            return 2
        case _:
            return 3


# A case earlier ones cover advances, since a value they miss reaches it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "covered"
# CHECK: {{^ *}}hlcf.match (
# CHECK-NEXT: {
# CHECK: hlcf.unreachable ()
# CHECK-NEXT: }
# CHECK: hlcf.return
# CHECK-NEXT: }
# CHECK: {
# CHECK-NEXT: ^block
# CHECK-NEXT: hlcf.match_next ()
# CHECK-NEXT: }
# CHECK: hlcf.match (
# CHECK: hlcf.return
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.unreachable ()
# CHECK-NEXT: }
def covered(s: Side) -> Int:
    match s:
        case .left | .right:
            return 1
        case .left:
            return 2
        case .top | .right:
            return 3


# A path two commands need is read once, ahead of the first.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "shared"
# CHECK: [[ELEMENT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$elem
# CHECK: kgen.func_symbol <"Slot._unsafe_get_union_payload
# CHECK-NEXT: lit.ref_store ({{.*}}, [[ELEMENT]])
# CHECK-NOT: kgen.func_symbol <"Slot._unsafe_get_union_payload
# CHECK: lit.ref_load ([[ELEMENT]])
# CHECK: hlcf.match_next ()
# CHECK-NOT: kgen.func_symbol <"Slot._unsafe_get_union_payload
# CHECK: ([[ELEMENT]]
# CHECK-NOT: kgen.func_symbol <"Slot._unsafe_get_union_payload
# CHECK: hlcf.return
def shared(slot: Slot) -> Int:
    match slot:
        case .full(1 as n):
            return n
        case _:
            return 0


# A `case` condition is a one-case match in the `else` of the branch before it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "chain"
# CHECK: hlcf.if (
# CHECK: hlcf.return
# CHECK-NEXT: }
# CHECK: hlcf.match (
# CHECK: hlcf.yield ()
# CHECK: "SIMD.__eq__"
# CHECK-NEXT: hlcf.if (
# CHECK: hlcf.yield ()
# CHECK: hlcf.match_next ()
# CHECK: hlcf.return
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.yield ()
def chain(x: Int, t: Tuple[Int, Int]) -> Int:
    if x > 3:
        return x
    elif case (1, n) = t:
        return n
    return 0
