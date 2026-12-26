# RUN: mojito import-mojo %s | FileCheck %s

# A reference into a list's elements, read after an `append` that may have
# moved them. The pin refuses this program ("use of invalidated interior
# reference"), and so does `check-lifetimes`, by what is read here, before it.
# A call reads its operands, then invalidates what it mutates, so one may pass
# a reference that it makes stale itself.


def peek(p: Pointer[List[Int], _]) -> Int:
    return p[][0]


# The binding borrows the list's `element` interior, `append` invalidates the
# list's interiors, and the read after it goes through the binding.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stale_reference"
# CHECK: [[VALUES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"values"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"first"
# CHECK: mojito.loans_establish ([[FIRST]], [[VALUES]], [[VALUES]]) {{.*}}mojito.loans <[<true, {{.*}}, Absent, Some[Interior(Known("element"))]>], Absent>]
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]])
# CHECK: [[LIST:[a-z0-9_]+]] = mojito.ref_make ([[VALUES]])
# CHECK: {{.*}} = kgen.call ([[LIST]], {{.*}}) [] [callee: kgen.func_symbol <"List.append"
# CHECK-NEXT: mojito.interiors_invalidate ([[VALUES]]) [] [mojito_invalidate: mojito.invalidate <[], false>]
# CHECK-NOT: mojito.loans_establish
# CHECK: [[READ:[a-z0-9_]+]] = mojito.ref_make ([[FIRST]])
# CHECK: lit.ref_pack_create ([[READ]])
def stale_reference():
    var values: List[Int] = [10, 20, 30]
    ref first = values[0]
    values.append(4)
    print(first)


# A call mutates the origin its argument's type names mutably, though it takes
# the argument by `read`, and not an origin the type names immutably. `as_imm`
# takes the mutable pointer itself. The result is built in place in its `var`,
# ahead of the invalidation.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stale_through_a_carrier"
# CHECK: [[VALUES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"values"
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.as_imm"
# CHECK-NEXT: mojito.interiors_invalidate ([[VALUES]])
# CHECK-NEXT: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"peek"
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]])
# CHECK: [[WRITTEN:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"peek"
# CHECK-NEXT: lit.ref_store ([[WRITTEN]], {{.*}})
# CHECK-NEXT: mojito.interiors_invalidate ([[VALUES]]) [] [mojito_invalidate: mojito.invalidate <[], false>]
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]])
def stale_through_a_carrier():
    var values: List[Int] = [10, 20, 30]
    var read = peek(Pointer(to=values).as_imm())
    var written = peek(Pointer(to=values))
    print(read, written)
