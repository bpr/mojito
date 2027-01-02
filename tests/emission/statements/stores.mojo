# RUN: mojito import-mojo %s | FileCheck %s

# An assignment forms its target, then evaluates its value, then stores it. A
# subscript its `__getitem__` loads and its `__setitem__` stores is upstream's
# `SubscriptDLValue`, whose every load is a call of the getter and every store a
# call of the setter.


struct P(ImplicitlyCopyable, Movable):
    var x: Int
    var name: String

    def __init__(out self, x: Int):
        self.x = x
        self.name = "p"


struct Held(Movable):
    var p: P

    def __init__(out self):
        self.p = P(1)

    def __getitem__(self, i: Int) -> P:
        return self.p

    def __setitem__(mut self, i: Int, p: P):
        self.p = p


struct Lent(Movable):
    var p: P

    def __init__(out self):
        self.p = P(1)

    def __getitem__(ref self, i: Int) -> ref[self.p] P:
        return self.p


@no_inline
def rhs(i: Int) -> Int:
    return i


@no_inline
def grow(mut p: P, n: Int):
    p.x += n


# A plain store calls no getter, and passes the setter the value where it lies.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "through_a_setter"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: [[VALUE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"P.__init__"
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[SLOT:[a-z0-9_]+]])
# CHECK: [[KEPT:[a-z0-9_]+]] = mojito.ref_make ([[SLOT]])
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: kgen.call ({{.*}}, [[KEPT]]) [] [callee: kgen.func_symbol <"Held.__setitem__"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
def through_a_setter(mut h: Held):
    h[0] = P(rhs(1))


# A store into a field loads the value around it once the field's is evaluated,
# writes the field there, and stores that value.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "a_field"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: [[VALUE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK-NOT: kgen.func_symbol <"Held.__setitem__"
# CHECK: [[LOADED:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Held.__getitem__"
# CHECK-NEXT: lit.ref_store ([[LOADED]], [[SLOT:[a-z0-9_]+]])
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SLOT]]) [] [field: builtin.string "x"]
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[FIELD]])
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: [[KEPT:[a-z0-9_]+]] = mojito.ref_make ([[SLOT]])
# CHECK: kgen.call ({{.*}}, [[KEPT]]) [] [callee: kgen.func_symbol <"Held.__setitem__"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
def a_field(mut h: Held):
    h[0].x = rhs(1)


# An augmented one calls the getter to read the field, a copy, and again to
# write it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "an_augmented_field"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: [[VALUE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK-NOT: kgen.func_symbol <"SIMD.__iadd__"
# CHECK: [[LOADED:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Held.__getitem__"
# CHECK-NEXT: lit.ref_store ([[LOADED]], [[SLOT:[a-z0-9_]+]])
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SLOT]]) [] [field: builtin.string "x"]
# CHECK-NEXT: [[READ:[a-z0-9_]+]] = lit.ref_load ([[FIELD]])
# CHECK-NEXT: [[COPY:[a-z0-9_]+]] = mojito.value_copy ([[READ]])
# CHECK-NEXT: lit.ref_store ([[COPY]], [[SUM:[a-z0-9_]+]])
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[SUM]])
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: kgen.call ([[RECEIVER]], [[VALUE]]) [] [callee: kgen.func_symbol <"SIMD.__iadd__"
# CHECK-NOT: kgen.func_symbol <"Held.__setitem__"
# CHECK: [[LOADED:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Held.__getitem__"
# CHECK-NEXT: lit.ref_store ([[LOADED]], [[SLOT:[a-z0-9_]+]])
# CHECK: [[DONE:[a-z0-9_]+]] = lit.load_consume ([[SUM]])
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SLOT]]) [] [field: builtin.string "x"]
# CHECK-NEXT: lit.ref_store ([[DONE]], [[FIELD]])
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: [[KEPT:[a-z0-9_]+]] = mojito.ref_make ([[SLOT]])
# CHECK: kgen.call ({{.*}}, [[KEPT]]) [] [callee: kgen.func_symbol <"Held.__setitem__"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
def an_augmented_field(mut h: Held):
    h[0].x += rhs(1)


# A getter that returns a reference is the target, so it is called first, and the
# reference held while the value is evaluated.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "through_a_reference"
# CHECK-NOT: kgen.func_symbol <"rhs"
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Lent.__getitem__"
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[HANDLE:[a-z0-9_]+]])
# CHECK-NOT: kgen.func_symbol <"Lent.__getitem__"
# CHECK: [[VALUE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[HANDLE]]) [] [field: builtin.string "x"]
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[FIELD]])
# CHECK-NOT: kgen.func_symbol <"Lent.__getitem__"
def through_a_reference(mut l: Lent):
    l[0].x = rhs(1)


# A call loads the argument of a `mut` parameter with its others, and stores it
# once it has returned.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stored_back"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: [[N:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK-NOT: kgen.func_symbol <"grow"
# CHECK: [[LOADED:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Held.__getitem__"
# CHECK-NEXT: lit.ref_store ([[LOADED]], [[SLOT:[a-z0-9_]+]])
# CHECK: [[LENT:[a-z0-9_]+]] = mojito.ref_make ([[SLOT]])
# CHECK-NOT: kgen.func_symbol <"Held.__setitem__"
# CHECK: kgen.call ([[LENT]], [[N]]) [] [callee: kgen.func_symbol <"grow"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: [[KEPT:[a-z0-9_]+]] = mojito.ref_make ([[SLOT]])
# CHECK: kgen.call ({{.*}}, [[KEPT]]) [] [callee: kgen.func_symbol <"Held.__setitem__"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
def stored_back(mut h: Held):
    grow(h[0], rhs(1))


# A walrus keeps the value it stores, and yields that.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "kept"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: [[VALUE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"P.__init__"
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[SLOT:[a-z0-9_]+]])
# CHECK-NEXT: [[MOVED:[a-z0-9_]+]] = lit.load_consume ([[SLOT]])
# CHECK-NEXT: lit.ref_store ([[MOVED]], [[KEEP:[a-z0-9_]+]])
# CHECK-NOT: mojito.value_copy
# CHECK: [[LENT:[a-z0-9_]+]] = mojito.ref_make ([[KEEP]])
# CHECK: kgen.call ({{.*}}, [[LENT]]) [] [callee: kgen.func_symbol <"Held.__setitem__"
# CHECK-NOT: kgen.func_symbol <"Held.__getitem__"
# CHECK: lit.load_consume ([[KEEP]])
def kept(mut h: Held) -> Int:
    return (h[0] := P(rhs(1))).x
