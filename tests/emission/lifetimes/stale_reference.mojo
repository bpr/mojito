# RUN: mojito import-mojo %s | FileCheck %s

# A reference into a list's elements, read after an `append` that may have
# moved them. The pin refuses this program ("use of invalidated interior
# reference"), and so does `check-lifetimes`, by what is read here, before it.

# The binding borrows the list's `element` interior, `append` invalidates the
# list's interiors, and the read after it goes through the binding.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stale_reference"
# CHECK: [[VALUES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"values"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"first"
# CHECK: mojito.loans_establish ([[FIRST]], [[VALUES]], [[VALUES]]) {{.*}}mojito.loans <[<true, {{.*}}, Absent, Some[Interior(Known("element"))]>], Absent>]
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]])
# CHECK: [[LIST:[a-z0-9_]+]] = mojito.ref_make ([[VALUES]])
# CHECK: mojito.interiors_invalidate ([[VALUES]]) [] [mojito_invalidate: mojito.invalidate <[], false>]
# CHECK-NEXT: {{.*}} = kgen.call ([[LIST]], {{.*}}) [] [callee: kgen.func_symbol <"List.append"
# CHECK-NOT: mojito.loans_establish
# CHECK: [[READ:[a-z0-9_]+]] = mojito.ref_make ([[FIRST]])
# CHECK: lit.ref_pack_create ([[READ]])
def stale_reference():
    var values: List[Int] = [10, 20, 30]
    ref first = values[0]
    values.append(4)
    print(first)
