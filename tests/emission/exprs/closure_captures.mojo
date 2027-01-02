# RUN: mojito import-mojo %s | FileCheck %s

# A capture of a closure's body is a local holding a reference, as upstream's
# `ClosureEmitter` holds one. The body is emitted before its storage is, and
# then lifted into the storage's method: each reference is made at its head, to
# the field keeping the capture, through an origin parameter of the storage.
# CHECK-NOT: $captured


# What the list names is bound as the body opens, in the order of the list,
# before any local.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "listed$body$__storage.body"
# CHECK: ^{{.*}}([[SELF:[a-z0-9_]+]]: lit.ref <lit.struct <"listed$body$__storage"
# CHECK: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a", true>
# CHECK-NEXT: [[B:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"b", true>
# CHECK-NEXT: [[T:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"t", false>
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "a"]
# CHECK-NEXT: [[BORROW:[a-z0-9_]+]] = mojito.ref_make ([[FIELD]])
# CHECK-NEXT: [[HANDLE:[a-z0-9_]+]] = lit.ref_load ([[BORROW]])
# CHECK-NEXT: lit.ref_store ([[HANDLE]], [[A]]) {{.*}}kgen.param_decl_ref <"listed$body$__storage", 0, "__origin_a">
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "b"]
# CHECK-NEXT: [[BORROW:[a-z0-9_]+]] = mojito.ref_make ([[FIELD]])
# CHECK-NEXT: [[HANDLE:[a-z0-9_]+]] = lit.ref_load ([[BORROW]])
# CHECK-NEXT: lit.ref_store ([[HANDLE]], [[B]]) {{.*}}kgen.param_decl_ref <"listed$body$__storage", 1, "__origin_b">
# CHECK-NEXT: [[X:[a-z0-9_]+]] = lit.ref_load (
# CHECK-NEXT: lit.ref_store ([[X]], [[T]])
def listed():
    var a = 1
    var b = 2

    def body(x: Int) {imm a, mut b}:
        var t = x
        b += t + a

    body(3)


# What the default captures is bound before the first statement that names it,
# past the locals of those before, and the head still makes each reference.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "first_use$body$__storage.body"
# CHECK: ^{{.*}}([[SELF:[a-z0-9_]+]]: lit.ref <lit.struct <"first_use$body$__storage"
# CHECK: [[T:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"t", false>
# CHECK-NEXT: [[U:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"u", false>
# CHECK-NEXT: [[B:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"b", true>
# CHECK-NEXT: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a", true>
# CHECK-NOT: lit.ref_store
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "b"]
# CHECK-NEXT: [[BORROW:[a-z0-9_]+]] = mojito.ref_make ([[FIELD]])
# CHECK-NEXT: [[HANDLE:[a-z0-9_]+]] = lit.ref_load ([[BORROW]])
# CHECK-NEXT: lit.ref_store ([[HANDLE]], [[B]]) {{.*}}kgen.param_decl_ref <"first_use$body$__storage", 0, "__origin_b">
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "a"]
# CHECK-NEXT: [[BORROW:[a-z0-9_]+]] = mojito.ref_make ([[FIELD]])
# CHECK-NEXT: [[HANDLE:[a-z0-9_]+]] = lit.ref_load ([[BORROW]])
# CHECK-NEXT: lit.ref_store ([[HANDLE]], [[A]]) {{.*}}kgen.param_decl_ref <"first_use$body$__storage", 1, "__origin_a">
# CHECK-NEXT: [[X:[a-z0-9_]+]] = lit.ref_load (
# CHECK-NEXT: lit.ref_store ([[X]], [[T]])
# CHECK: mojito.ref_make ([[B]])
# CHECK: mojito.ref_make ([[A]])
def first_use():
    var a = 1
    var b = 2

    def body(x: Int) {mut}:
        var t = x
        var u = t
        b += u
        print(a)

    body(3)


# One only a closure the body declares names is bound at that closure's
# declaration, which captures it through this body.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "forwarded$outer$__storage.outer"
# CHECK: ^{{.*}}([[SELF:[a-z0-9_]+]]: lit.ref <lit.struct <"forwarded$outer$__storage"
# CHECK: [[T:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"t", false>
# CHECK-NEXT: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a", true>
# CHECK-NEXT: [[INNER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"inner", false>
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "a"]
# CHECK-NEXT: [[BORROW:[a-z0-9_]+]] = mojito.ref_make ([[FIELD]])
# CHECK-NEXT: [[HANDLE:[a-z0-9_]+]] = lit.ref_load ([[BORROW]])
# CHECK-NEXT: lit.ref_store ([[HANDLE]], [[A]]) {{.*}}kgen.param_decl_ref <"forwarded$outer$__storage", 0, "__origin_a">
# CHECK: [[LENT:[a-z0-9_]+]] = mojito.ref_make ([[A]])
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = kgen.call ([[LENT]]) [] [callee: kgen.func_symbol <"forwarded$outer$ov$Int$inner$__storage.__init__"
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[INNER]])
def forwarded():
    var a = 1

    def outer(x: Int) {mut}:
        var t = x

        def inner(y: Int) {mut}:
            a += y

        inner(t)

    outer(3)


# A method's closure that captures `self` takes its storage by another name.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Counter.go$add$__storage.add"
# CHECK: ^{{.*}}([[SELF:[a-z0-9_]+]]: lit.ref <lit.struct <"Counter.go$add$__storage"
# CHECK: [[METHOD:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"self", true>
# CHECK-NEXT: [[K:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"k", true>
# CHECK-NEXT: [[T:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"t", false>
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "self"]
# CHECK-NEXT: [[BORROW:[a-z0-9_]+]] = mojito.ref_make ([[FIELD]])
# CHECK-NEXT: [[HANDLE:[a-z0-9_]+]] = lit.ref_load ([[BORROW]])
# CHECK-NEXT: lit.ref_store ([[HANDLE]], [[METHOD]]) {{.*}}kgen.param_decl_ref <"Counter.go$add$__storage", 0, "__origin_self">
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "k"]
# CHECK-NEXT: [[BORROW:[a-z0-9_]+]] = mojito.ref_make ([[FIELD]])
# CHECK-NEXT: [[HANDLE:[a-z0-9_]+]] = lit.ref_load ([[BORROW]])
# CHECK-NEXT: lit.ref_store ([[HANDLE]], [[K]]) {{.*}}kgen.param_decl_ref <"Counter.go$add$__storage", 1, "__origin_k">
# CHECK: lit.ref_struct_ger ([[METHOD]]) [] [field: builtin.string "n"]
struct Counter(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def go(mut self, k: Int):
        def add(x: Int) {mut self, imm}:
            var t = x + k
            self.n += t

        add(k)


def apply[f: def(Int) thin -> Int](x: Int) -> Int:
    return f(x)


# A reference to a capture-free `def` of a closure is applied to the parameters
# the closure's storage declares, the one it names and no other, then to the
# arguments its own bracket binds.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "references$outer$__storage.outer"
# CHECK: kgen.func_symbol <"apply", [Val(kgen.func_symbol <"references$outer$ov$Int$helper$ov$Int", [Val(kgen.param_decl_ref <"references$outer$__storage", 0, "n"> : [[INT:lit.struct <"SIMD" [^)]*[)][^)]*[)]\]>]])]>
# CHECK: kgen.func_symbol <"apply", [Val(kgen.func_symbol <"references$outer$ov$Int$own$ov$Int", [Val(kgen.param_decl_ref <"references$outer$__storage", 0, "n"> : [[INT]]), Val(
def references[unused: Int, n: Int]():
    var k = 3

    def outer(x: Int) {imm k}:
        def helper(y: Int) -> Int:
            return y * n

        def own[m: Int](y: Int) -> Int:
            return y * n + m

        print(apply[helper](x) + apply[own[5]](x) + k)

    outer(4)


# The storage declares the enclosing parameter a capture-free `def` its body
# calls reads, which the body itself names nowhere.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "keyed$sibling$__storage.sibling"
# CHECK: ^{{.*}}({{[a-z0-9_]+}}: lit.ref <lit.struct <"keyed$sibling$__storage" [Val(kgen.param_decl_ref <"keyed$sibling$__storage", 0, "k">
# CHECK: kgen.func_symbol <"keyed$inner$ov$Int"
def keyed[k: Int](n: Int) -> Int:
    def inner(y: Int) -> Int:
        return y + k

    def sibling(y: Int) {imm n} -> Int:
        return inner(y) + n

    return sibling(1)
