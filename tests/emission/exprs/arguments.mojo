# RUN: mojito import-mojo %s | FileCheck %s

# A call's arguments are written in source order, then converted in the callee's
# parameter order, then loaded, as upstream's `emitArgValues` and
# `emitPreemittedArgumentAsDynamicValue` go over them.


struct A(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


struct W(Movable):
    var v: Int

    @implicit
    def __init__(out self, a: A):
        self.v = a.v


def make(v: Int) -> A:
    return A(v)


def later(v: Int) -> Int:
    return v


def bump(mut v: Int) -> Int:
    v += 1
    return v


def converts(x: W, y: Int):
    pass


def owns(var x: A, var y: A):
    pass


def reads(x: Int, y: Int):
    pass


def collects(x: W, *xs: W):
    pass


# The later argument is evaluated before the earlier one is converted.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "conversion"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"make"
# CHECK-NOT: kgen.func_symbol <"W.__init__
# CHECK: [[LATER:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"later"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"W.__init__
# CHECK: kgen.call ({{.*}}, [[LATER]]) [] [callee: kgen.func_symbol <"converts"
def conversion():
    converts(make(1), later(2))


# A keyword call evaluates its arguments as they are written, and converts them
# by parameter.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "keywords"
# CHECK: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a"
# CHECK: [[B:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"b"
# CHECK: [[X:[a-z0-9_]+]] = lit.ref_load ([[B]]) [] [mojito_var_use: mojito.var_use <Copy
# CHECK-NEXT: [[Y:[a-z0-9_]+]] = lit.ref_load ([[A]]) [] [mojito_var_use: mojito.var_use <Copy
# CHECK-NEXT: kgen.call ([[X]], [[Y]]) [] [callee: kgen.func_symbol <"owns"
def keywords(a_v: Int):
    var a = make(a_v)
    var b = make(a_v)
    owns(y=a, x=b)


# A name is loaded after every argument, a `mut` parameter's too.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "late_load"
# CHECK: [[LATER:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"bump"
# CHECK: [[READ:[a-z0-9_]+]] = lit.ref_load
# CHECK-NEXT: kgen.call ([[READ]], [[LATER]]) [] [callee: kgen.func_symbol <"reads"
def late_load(mut p: Int):
    reads(p, bump(p))


# What a `*args` collects is converted ahead of the parameter before it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "collected"
# CHECK: [[FIRST:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"make"
# CHECK-NEXT: lit.ref_store ([[FIRST]], [[FIRST_SLOT:[a-z0-9_]+]])
# CHECK: [[SECOND:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"make"
# CHECK-NEXT: lit.ref_store ([[SECOND]], [[SECOND_SLOT:[a-z0-9_]+]])
# CHECK-NEXT: [[SOURCE:[a-z0-9_]+]] = mojito.ref_make ([[SECOND_SLOT]])
# CHECK-NEXT: kgen.call ([[SOURCE]]) [] [callee: kgen.func_symbol <"W.__init__
# CHECK: [[SOURCE:[a-z0-9_]+]] = mojito.ref_make ([[FIRST_SLOT]])
# CHECK-NEXT: kgen.call ([[SOURCE]]) [] [callee: kgen.func_symbol <"W.__init__
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"collects"
def collected():
    collects(make(1), make(2))
