# RUN: mojito import-mojo %s | FileCheck %s

# A compile-time statement is one op, its regions built from the suites it
# spells, as upstream's `parseIf`, `parseComptimeFor`, and `emitComptimeCases`
# build them.


def note(n: Int):
    pass


# One arm per condition, then the `else`, each yielding.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "arms"
# CHECK: hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_expr <lt, {{.*}}, kgen.param_expr <lt,
# CHECK-COUNT-3: hlcf.comptime_yield ()
# CHECK-NOT: hlcf.comptime_yield ()
# CHECK: hlcf.return
def arms[n: Int]() -> Int:
    var r = 0
    comptime if n > 0:
        r = 1
    elif n < 0:
        r = 2
    else:
        r = 3
    return r


# An arm a closed condition rules out holds no op of its suite: the first, and
# the `else` after a condition closed `True`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "ruled_out"
# CHECK: hlcf.comptime_if () [] [conds: builtin.vec [kgen.simd <false :
# CHECK: ^
# CHECK-NEXT: hlcf.unreachable ()
# CHECK-NEXT: }
# CHECK: kgen.func_symbol <"note"
# CHECK: hlcf.comptime_yield ()
# CHECK: kgen.func_symbol <"note"
# CHECK: hlcf.comptime_yield ()
# CHECK-NEXT: }
# CHECK: ^
# CHECK-NEXT: hlcf.unreachable ()
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.return
def ruled_out[n: Int]():
    comptime if False:
        note(1)
    elif n > 0:
        note(2)
    elif True:
        note(3)
    else:
        note(4)


# An assertion is an op of its block, which one that folds to `False` ends.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "asserted"
# CHECK: hlcf.comptime_if (
# CHECK: kgen.param_assert () [] [message: mojito.string <"big" : kgen.string >, cond: kgen.param_expr <lt,
# CHECK-NOT: hlcf.unreachable
# CHECK: hlcf.return
# CHECK-NEXT: }
# CHECK: kgen.param_assert () [] [message: mojito.string <"small" : kgen.string >, cond: kgen.simd <false :
# CHECK-NEXT: hlcf.unreachable ()
# CHECK-NEXT: }
def asserted[n: Int]() -> Int:
    comptime if n > 0:
        comptime assert n < 9, "big"
        return 1
    else:
        comptime assert False, "small"


# The body opens with the `has_next` test, whose `else` leaves the loop.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "unrolled"
# CHECK: hlcf.comptime_for (
# CHECK: ^
# CHECK-NEXT: hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_expr <apply, [kgen.func_symbol <"__module$std$builtin$$stubs$paramfor_has_next"
# CHECK: kgen.func_symbol <"note"
# CHECK-NEXT: hlcf.comptime_for_continue ()
# CHECK-NEXT: }
# CHECK: ^
# CHECK-NEXT: hlcf.comptime_for_break ()
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.unreachable ()
# CHECK-NEXT: }
# CHECK: ^
# CHECK-NEXT: hlcf.unreachable ()
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.return
def unrolled():
    comptime for i in range(3):
        note(i)


# A tested case is an arm, its guard a conjunct of the condition, and the one
# that always matches the `else`. No arm runs the body of the case that the
# first one covers.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "cases"
# CHECK: hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_expr <eq, {{.*}}, kgen.param_expr <lt,
# CHECK: pop.int_literal <10>
# CHECK: hlcf.comptime_yield ()
# CHECK-NOT: pop.int_literal <11>
# CHECK: kgen.param_constant {{.*}}kgen.param_decl_ref <"cases", 0, "n">
# CHECK: hlcf.comptime_yield ()
# CHECK: pop.int_literal <12>
# CHECK: hlcf.comptime_yield ()
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.return
def cases[n: Int]():
    comptime match n:
        case 1:
            note(10)
        case 1:
            note(11)
        case k if k > 5:
            note(k)
        case _:
            note(12)


# With no case that always matches, the `else` holds nothing.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "no_else"
# CHECK: hlcf.comptime_if (
# CHECK: kgen.func_symbol <"note"
# CHECK: hlcf.comptime_yield ()
# CHECK-NEXT: }
# CHECK: ^
# CHECK-NEXT: hlcf.comptime_yield ()
# CHECK-NEXT: }
def no_else[n: Int]():
    comptime match n:
        case 1:
            note(20)


# A lone case that always matches needs no op of its own.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "lone"
# CHECK-NOT: hlcf.comptime_if
# CHECK: kgen.func_symbol <"note"
# CHECK-NEXT: hlcf.return
def lone[n: Int]():
    comptime match n:
        case k:
            note(k)
