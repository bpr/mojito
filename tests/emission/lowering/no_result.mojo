# RUN: mojito emit-mir %s | mojito opt -elaborate-generators | FileCheck %s --check-prefix=CONCRETE

# An op that yields nothing defines no value: a fence, and an external call of
# a `void` function.

from std.atomic import fence
from std.memory.alloc import unsafe_alloc


# CONCRETE-LABEL: kgen.func {{.*}}mojito_symbol: builtin.string "main"
# CONCRETE-NOT: = pop.fence
# CONCRETE: {{^ *}}pop.fence () [] [ordering: pop.atomic_ordering <SeqCst>
# CONCRETE-NOT: = pop.fence
# CONCRETE-NOT: = pop.external_call ({{.*}}mojito.string <"mjrt_free"
# CONCRETE: {{^ *}}pop.external_call ({{.*}}mojito.string <"mjrt_free"
# CONCRETE-NOT: = pop.external_call ({{.*}}mojito.string <"mjrt_free"
def main():
    fence()
    var p: Pointer[Int, MutUntrackedOrigin] = unsafe_alloc[Int](2)
    p.unsafe_free()
