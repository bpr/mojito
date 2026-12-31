# RUN: mojito import-mojo %s | FileCheck %s

# A call carries the signature its callee's generator holds, though the callee
# stands below its caller: every declaration's op is made before any body's.


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "above"
# CHECK: kgen.call {{.*}}[callee: kgen.func_symbol <"below", []> : [[BELOW:kgen.generator <.*>]], mojito_call:
def above(n: Int) -> UInt:
    return below(n, by=2)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "below", funcTypeGenerator: builtin.type
# CHECK-SAME: [[BELOW]], inlineLevel:
# CHECK-SAME: mojito_slots: mojito.slots <[<"n", false>, <"by", false>]>
def below(n: Int, by: UInt = 3) -> UInt:
    return by


# Two functions that call each other each carry the other's.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "even"
# CHECK-SAME: funcTypeGenerator: builtin.type [[EVEN:kgen.generator <.*>]], inlineLevel:
# CHECK: kgen.call {{.*}}[callee: kgen.func_symbol <"odd", []> : [[ODD:kgen.generator <.*>]], mojito_call:
def even(n: Int) raises -> Bool:
    return True if n == 0 else odd(n - 1)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "odd", funcTypeGenerator: builtin.type
# CHECK-SAME: [[ODD]], inlineLevel:
# CHECK: kgen.call {{.*}}[callee: kgen.func_symbol <"even", []> : [[EVEN]], mojito_call:
def odd(n: Int) raises -> Bool:
    return False if n == 0 else even(n - 1)
