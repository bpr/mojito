# RUN: mojito import-mojo %s | FileCheck %s

# Control flow is structured: each statement or expression that branches is
# one op holding its parts as regions of one block.


# The statements after a `return` are erased before they are emitted.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "dead_code"
# CHECK: [[X:[a-z0-9_]+]] = lit.ref_load
# CHECK-NEXT: hlcf.return [[X]]
# CHECK-NEXT: }
def dead_code(x: Int) -> Int:
    return x
    if x > 0:
        print(x)
    return 0


# Every part of a `try` is a region of its op, whichever way it leaves: the
# body, the `else`, the `finally`, and the handler. Each is one block, so its
# last op ends the region.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "try_parts"
# CHECK: hlcf.loop () [] [label: builtin.string [[LOOP:"loop<[0-9]+>"]]]
# CHECK: lit.try () [] [label: builtin.string "try<0>"
# CHECK: lit.try () [] [label: builtin.string [[TRY:"try<1>"]]
# CHECK: hlcf.if
# CHECK: hlcf.continue () [] [label: builtin.string [[LOOP]]]
# CHECK-NEXT: }
# CHECK: hlcf.if
# CHECK: hlcf.break () [] [label: builtin.string [[LOOP]]]
# CHECK-NEXT: }
# CHECK: hlcf.if
# CHECK: lit.try_raise () [] [label: builtin.string [[TRY]]
# CHECK-NEXT: }
# CHECK: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: mojito.string <"else" : kgen.string >)]> | Constant(Struct<"StringLiteral"
# CHECK: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: mojito.string <"finally" : kgen.string >)]> | Constant(Struct<"StringLiteral"
# CHECK: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: hlcf.continue () [] [label: builtin.string [[LOOP]]]
# CHECK-NEXT: }
# CHECK: hlcf.continue () [] [label: builtin.string [[LOOP]]]
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.return
# CHECK-NEXT: }
def try_parts() raises:
    for i in range(4):
        try:
            if i == 1:
                continue
            if i == 3:
                break
            if i == 2:
                raise Error("two")
        except e:
            print(e)
            continue
        else:
            print("else", i)
        finally:
            print("finally", i)


# `and`, the `Int` ternary, the `String` ternary (stored, not yielded), the
# chain's two nested `if`s, then the comprehension's loop with its filter.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "expressions"
# CHECK: [[C:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"c"
# CHECK: [[BOTH:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"both"
# CHECK: [[N:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"n"
# CHECK: [[S:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"s"
# CHECK: [[CHAINED:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"chained"
# CHECK: [[RESULT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$sc
# CHECK: lit.ref_store ({{.*}}, [[C]])
# CHECK-NEXT: lit.ref_load
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = hlcf.if ({{.*}}) [] []: <{{.*}} -> (lit.struct <"Bool" []>)>
# CHECK: lit.ref_store ([[VALUE]], [[BOTH]])
# CHECK-NEXT: lit.ref_load
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = hlcf.if ({{.*}}) [] []: <{{.*}} -> (lit.struct <"SIMD" {{.*}})>
# CHECK: lit.ref_store ([[VALUE]], [[N]])
# CHECK-NEXT: lit.ref_load
# CHECK-NEXT: {{^ *}}hlcf.if ({{.*}}) [] []: <{{.*}} -> ()>
# CHECK: lit.ref_store ({{.*}}, [[RESULT]])
# CHECK: lit.ref_store ({{.*}}, [[RESULT]])
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.load_consume ([[RESULT]])
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[S]])
# CHECK: [[VALUE:[a-z0-9_]+]] = hlcf.if ({{.*}}) [] []: <{{.*}} -> (lit.struct <"Bool" []>)>
# CHECK: [[INNER:[a-z0-9_]+]] = hlcf.if ({{.*}}) [] []: <{{.*}} -> (lit.struct <"Bool" []>)>
# CHECK: hlcf.yield ([[INNER]])
# CHECK: lit.ref_store ([[VALUE]], [[CHAINED]])
# CHECK-NOT: hlcf.if (
# CHECK: hlcf.loop
# CHECK: "SIMD.__gt__$ov$Self"
# CHECK-NEXT: {{^ *}}hlcf.if ({{.*}}) [] []: <{{.*}} -> ()>
# CHECK-NOT: hlcf.{{if|loop}} (
def expressions():
    var xs: List[Int] = [1, -2, 3]
    var c = len(xs) > 1
    var both = c and len(xs) == 3
    var n = 1 if c else 2
    var s = String("a") if c else String("b")
    var chained = 0 < n < 3 < 4
    var ys = [x for x in xs if x > 0]
    print(both, n, s, chained, len(ys))


comptime N = 3


# A `comptime if` is one op, its `elif` a condition of it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "comptime_if"
# CHECK: hlcf.comptime_if () [] [conds: builtin.vec [kgen.simd <true : kgen.simd <Known(1), Known(bool)>>, kgen.simd <true : kgen.simd <Known(1), Known(bool)>>]]: <() -> ()>
# CHECK: "big"
# CHECK-NOT: hlcf.{{comptime_if|if}} (
def comptime_if():
    comptime if N > 2:
        print("big")
    elif N > 1:
        print("mid")
    else:
        print("small")


def is_zero(n: Int) -> Bool:
    return n == 0


# The two conditions over parameters alone select an arm per instance, the
# `String` arms storing their result. An ordinary call and an `and` are
# run-time values, so their conditionals stay `if`s, the `and` one more.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "conditionals"
# CHECK: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a"
# CHECK: [[B:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"b"
# CHECK: [[C:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"c"
# CHECK: [[RESULT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$sc
# CHECK: [[VALUE:[a-z0-9_]+]] = hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_decl_ref <"conditionals", 0, "flag"> : {{.*}}]]: <() -> (lit.struct <"SIMD" {{.*}})>
# CHECK: lit.ref_store ([[VALUE]], [[A]])
# CHECK-NEXT: {{^ *}}hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_expr <{{.*}}kgen.param_decl_ref <"conditionals", 1, "n"> : {{.*}}]> : lit.struct <"Bool" []>]]: <() -> ()>
# CHECK: lit.ref_store ({{.*}}, [[RESULT]])
# CHECK: lit.ref_store ({{.*}}, [[RESULT]])
# CHECK: [[ZERO:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"is_zero"
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = hlcf.if ([[ZERO]])
# CHECK: lit.ref_store ([[VALUE]], [[B]])
# CHECK: [[EQUAL:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"SIMD.__eq__"
# CHECK-NEXT: [[AND:[a-z0-9_]+]] = hlcf.if ([[EQUAL]])
# CHECK: [[VALUE:[a-z0-9_]+]] = hlcf.if ([[AND]])
# CHECK: lit.ref_store ([[VALUE]], [[C]])
# CHECK-NOT: hlcf.{{if|comptime_if}} (
def conditionals[flag: Bool, n: Int]() -> Int:
    var a = 1 if flag else 2
    var s = String("on") if n > 0 else String("off")
    var b = 3 if is_zero(n) else 4
    var c = 5 if n == 0 and flag else 6
    print(s)
    return a + b + c


# What follows an `if` statement follows its op, in the same block.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "if_statement"
# CHECK: hlcf.if ({{.*}}) [] []: <{{.*}} -> ()>
# CHECK-COUNT-2: hlcf.yield
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.return
# CHECK-NEXT: }
def if_statement(a: Bool):
    if a:
        var x: Int = 1
    else:
        var y: Int = 2


# Every loop has its own label, and every `break` and `continue` names one.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "loops"
# CHECK: hlcf.loop () [] [label: builtin.string "loop<0>"]
# CHECK: hlcf.break () [] [label: builtin.string "loop<0>"]
# CHECK: hlcf.continue () [] [label: builtin.string "loop<0>"]
# CHECK: hlcf.continue () [] [label: builtin.string "loop<0>"]
# CHECK-NOT: "loop<0>"
# CHECK: hlcf.loop () [] [label: builtin.string "loop<1>"]
# CHECK: hlcf.break () [] [label: builtin.string "loop<1>"]
# CHECK: hlcf.break () [] [label: builtin.string "loop<1>"]
# CHECK: hlcf.continue () [] [label: builtin.string "loop<1>"]
# CHECK-NOT: "loop<
def loops():
    var n = 0
    while n < 3:
        n += 1
        if n == 2:
            continue
    else:
        print(n)
    for i in range(4):
        if i == 3:
            break
        elif i == 1:
            pass
        print(i)


# A `break` out of a `try` stays a `break` of the loop's label, in the `try`'s
# body. (The outer `try` is the loop's own, around `__next__`.)
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "break_crossing_try"
# CHECK: hlcf.loop () [] [label: builtin.string [[LOOP:"loop<[0-9]+>"]]]
# CHECK: lit.try () [] [label: builtin.string "try<0>"
# CHECK: lit.try () [] [label: builtin.string "try<1>"
# CHECK-NEXT: {
# CHECK-NEXT: ^
# CHECK-NEXT: hlcf.break () [] [label: builtin.string [[LOOP]]]
# CHECK-NEXT: }
def break_crossing_try():
    for i in range(3):
        try:
            break
        finally:
            print(i)
