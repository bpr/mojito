# What a conditional expression yields and what `and`/`or` test, after
# upstream's `mergeCValuesAcrossIfLikeOp` and `emitAndOr`.
# RUN: mojito import-mojo %s | FileCheck %s


def show(xs: List[Int]):
    pass


# Two places of one type yield the reference to the one selected, which
# nothing copies, and the reference borrows both.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "borrowed"
# CHECK: ^{{[a-z0-9]+}}([[A:[a-z0-9_]+]]: lit.ref {{.*}}, [[B:[a-z0-9_]+]]: lit.ref {{.*}}, [[C:[a-z0-9_]+]]: lit.ref
# CHECK-NOT: __copyinit__
# CHECK: [[SELECTED:[a-z0-9_]+]] = hlcf.if
# CHECK: [[LEFT:[a-z0-9_]+]] = mojito.ref_make ([[A]])
# CHECK: hlcf.yield ([[LEFT]])
# CHECK: [[RIGHT:[a-z0-9_]+]] = mojito.ref_make ([[B]])
# CHECK: hlcf.yield ([[RIGHT]])
# CHECK: lit.ref_store ([[SELECTED]], [[SLOT:[a-z0-9_]+]])
# CHECK: mojito.loans_establish ([[SLOT]], [[A]], [[B]])
# CHECK-NOT: __copyinit__
# CHECK: kgen.func_symbol <"show"
def borrowed(a: List[Int], b: List[Int], c: Bool):
    show(a if c else b)


# An arm its own branch builds makes the result an owned value, which the
# place arm is copied into.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "owned"
# CHECK: hlcf.if
# CHECK: lit.ref_load {{.*}}String.__copyinit__
# CHECK: hlcf.yield ()
# CHECK: String.__init__
# CHECK: hlcf.yield ()
def owned(a: String, c: Bool) -> String:
    return a if c else String("b")


# `or` tests its left place where it lies and copies it in the arm that yields
# it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "ored"
# CHECK: ^{{[a-z0-9]+}}([[A:[a-z0-9_]+]]: lit.ref
# CHECK-NOT: __copyinit__
# CHECK: [[TESTED:[a-z0-9_]+]] = mojito.ref_make ([[A]])
# CHECK: [[TRUTH:[a-z0-9_]+]] = kgen.call ([[TESTED]]){{.*}}String.__bool__
# CHECK-NOT: __copyinit__
# CHECK: hlcf.if ([[TRUTH]])
# CHECK: [[LEFT:[a-z0-9_]+]] = lit.ref_load ([[A]])
# CHECK: mojito.value_copy ([[LEFT]]){{.*}}String.__copyinit__
def ored(a: String, b: String) -> String:
    return a or b
