# RUN: mojito import-mojo %s | FileCheck %s

# Which slot each declaration, assignment, and read of a name is of.


# What follows a `return` or a `raise` in its block is never built, so nothing
# there has a slot.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "after_return"
# CHECK-NOT: mojito.var <"unreached"
# CHECK: hlcf.return
# CHECK-NOT: hlcf.return
# CHECK-NOT: mojito.var <"unreached"
def after_return(x: Int) -> Int:
    return 1
    if x > 0:
        var unreached = x
        print(unreached)
    return 3


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "after_raise"
# CHECK-NOT: mojito.var <"unreached"
# CHECK: lit.error_return
# CHECK-NOT: mojito.var <"unreached"
# CHECK-NOT: hlcf.return
def after_raise(x: Int) raises -> Int:
    raise Error("e")
    var unreached = x
    return unreached


# A comprehension's target has a slot apart from the parameter it is spelled
# as, a destructuring one's leaf included, and in any statement.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "targets_and_parameters"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a$shadow
# CHECK: [[SECOND:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a$shadow
# CHECK: lit.ref_store ({{.*}}, [[FIRST]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[FIRST]])
# CHECK: lit.ref_store ({{.*}}, [[SECOND]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[FIRST]])
def targets_and_parameters(a: Int, l: List[Tuple[Int, Int]]) -> Int:
    var x = [a + b for a, b in l]
    x[0] = [a for a, _ in l][0]
    return x[0] + a


# A loop's target has a slot apart from the variable it shadows.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "loop_target"
# CHECK: [[ITEM:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"item"
# CHECK: [[TARGET:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"item$shadow
# CHECK: lit.ref_store ({{.*}}, [[ITEM]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[ITEM]])
# CHECK: lit.ref_store ({{.*}}, [[TARGET]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[ITEM]])
def loop_target():
    var item = 1
    var items: List[Int] = [40]
    for item in items:
        print(item)
    print(item)


def pick(ref x: Int) -> ref[x] Int:
    return x


# Each `_ =` binds its value to a slot of its own, but a reference result to
# none, as upstream binds no variable for it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "discards"
# CHECK-NOT: mojito.var <"$discard
# CHECK: [[SUM:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$discard
# CHECK: [[STRING:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$discard
# CHECK-NOT: mojito.var <"$discard
# CHECK: kgen.call {{.*}}[callee: kgen.func_symbol <"pick"
# CHECK: [[VALUE:[a-z0-9_]+]] = kgen.call {{.*}}[callee: kgen.func_symbol <"SIMD.__add__"
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[SUM]])
# CHECK: [[VALUE:[a-z0-9_]+]] = kgen.call {{.*}}String.__init__
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[STRING]])
def discards():
    var n = 1
    _ = pick(n)
    _ = n + 1
    _ = String("s")


# An assignment in a `try` writes the variable in scope there, and no slot of
# its own.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "assigned_in_try"
# CHECK: [[OUTER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"h"
# CHECK: [[INNER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"h$shadow
# CHECK-NOT: mojito.var <"h$shadow
# CHECK: lit.ref_store ({{.*}}, [[OUTER]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[OUTER]])
# CHECK: lit.ref_store ({{.*}}, [[INNER]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[OUTER]])
# CHECK: lit.try ()
# CHECK-NOT: lit.ref_store ({{.*}}, [[OUTER]])
# CHECK: lit.ref_store ({{.*}}, [[INNER]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[OUTER]])
def assigned_in_try():
    var h = 1
    if True:
        var h = 2
        try:
            h = 5
            print(h)
        except e:
            print(e)
    print(h)


# Two handlers that name their errors alike have a slot each.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "handler_names"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"e"
# CHECK: [[SECOND:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"e$binding
# CHECK: lit.ref_store ({{.*}}, [[FIRST]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[FIRST]])
# CHECK: lit.ref_store ({{.*}}, [[SECOND]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[FIRST]])
def handler_names():
    try:
        raise Error("a")
    except e:
        print(e)
    try:
        raise Error("b")
    except e:
        print(e)


# Each call of a nested function calls the one its own block declares.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "sibling_functions"
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"[[NO_PARAMETER:sibling_functions\$nested[^"]*]]"
# CHECK: kgen.call ({{.+}}) [] [callee: kgen.func_symbol <"[[ONE_PARAMETER:sibling_functions\$nested[^"]*]]"
# CHECK: kgen.generator {{.*}}mojito_symbol: builtin.string "[[NO_PARAMETER]]"
# CHECK: ^{{.*}}():
# CHECK: kgen.generator {{.*}}mojito_symbol: builtin.string "[[ONE_PARAMETER]]"
# CHECK: ^{{[^(]*}}({{[a-z0-9_]+}}: lit.ref
def sibling_functions():
    if True:
        def nested() -> Int:
            return 1
        print(nested())
    if True:
        def nested(x: Int) -> Int:
            return x
        print(nested(42))
