# RUN: mojito import-mojo %s | FileCheck %s

# Expressions flatten to values in evaluation order, each binding one store.


# The sum is one call of `IntLiteral`'s `__add__` over the two constants, one
# store binds it, and the return reads the slot stored.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "arithmetic"
# CHECK: [[X:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x"
# CHECK-NEXT: [[ONE:[a-z0-9_]+]] = kgen.param_constant {{.*}}IntLiteral("1")
# CHECK-NEXT: [[TWO:[a-z0-9_]+]] = kgen.param_constant {{.*}}IntLiteral("2")
# CHECK-NEXT: [[SUM:[a-z0-9_]+]] = kgen.call ([[ONE]], [[TWO]]) [] [callee: kgen.func_symbol <"IntLiteral.__add__
# CHECK-NEXT: [[LANE:[a-z0-9_]+]] = mojito.literal_materialize ([[SUM]])
# CHECK-NEXT: [[INT:[a-z0-9_]+]] = kgen.struct_create ([[LANE]])
# CHECK-NEXT: lit.ref_store ([[INT]], [[X]])
# CHECK-NEXT: [[READ:[a-z0-9_]+]] = lit.ref_load ([[X]])
# CHECK-NEXT: hlcf.return [[READ]]
def arithmetic() -> Int:
    var x: Int = 1 + 2
    return x


def g(x: Int) -> Int:
    return x


def f(x: Int):
    pass


# `f(g(x))` reads `x`, calls `g` on it, and calls `f` on `g`'s result, with
# nothing between them.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nested_calls"
# CHECK: [[X:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x"
# CHECK: [[READ:[a-z0-9_]+]] = lit.ref_load ([[X]])
# CHECK-NEXT: [[INNER:[a-z0-9_]+]] = kgen.call ([[READ]]) [] [callee: kgen.func_symbol <"g"
# CHECK-NEXT: kgen.call ([[INNER]]) [] [callee: kgen.func_symbol <"f"
# CHECK-NEXT: hlcf.return
def nested_calls():
    var x = 1
    f(g(x))


# `t = s^` moves out of the variable. (An owned parameter takes the slot's
# storage instead, as a forward: `decls/slots.mojo`.)
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "transfer"
# CHECK: [[S:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"s"
# CHECK: [[T:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"t"
# CHECK: [[MOVED:[a-z0-9_]+]] = lit.load_consume ([[S]]) {{.*}}var_use <Move,
# CHECK-NEXT: lit.ref_store ([[MOVED]], [[T]])
def transfer():
    var s = String("a")
    var t = s^
    print(t)
