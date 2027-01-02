# RUN: mojito import-mojo %s | FileCheck %s

# The indexes of a subscript an accessor pair serves are held where they are
# written, with no load or conversion of them built, as upstream's
# `SubscriptDLValue` holds its `CallOperands`. Each accessor's call builds its
# own argument.


struct Key(ImplicitlyCopyable, Movable):
    var id: Int

    @implicit
    def __init__(out self, id: Int):
        self.id = id


struct Counts(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, i: Int) -> Int:
        return self.n

    def __setitem__(mut self, i: Int, n: Int):
        self.n = n


struct Keyed(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, key: Key) -> Int:
        return self.n

    def __setitem__(mut self, var key: Key, n: Int):
        self.n = n


struct Gathered(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, *keys: Key) -> Int:
        return self.n

    def __setitem__(mut self, *keys: Key, n: Int):
        self.n = n


struct Listed(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, keys: List[Int]) -> Int:
        return self.n

    def __setitem__(mut self, keys: Span[Int, _], n: Int):
        self.n = n


@no_inline
def rhs(mut i: Int) -> Int:
    i += 1
    return i


@no_inline
def one(i: Int) -> Int:
    return i


# A place is read at each call, so the setter stores at the index the right-hand
# side left.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "a_place"
# CHECK: [[LENT:[a-z0-9_]+]] = mojito.ref_make ([[I:[a-z0-9_]+]])
# CHECK-NEXT: {{.*}} = kgen.call ([[LENT]]) [] [callee: kgen.func_symbol <"rhs"
# CHECK: [[PLACE:[a-z0-9_]+]] = mojito.ref_make ([[I]])
# CHECK-NEXT: [[READ:[a-z0-9_]+]] = lit.ref_load ([[PLACE]])
# CHECK-NEXT: {{.*}} = kgen.call ({{.*}}, [[READ]]) [] [callee: kgen.func_symbol <"Counts.__getitem__"
# CHECK: [[PLACE:[a-z0-9_]+]] = mojito.ref_make ([[I]])
# CHECK-NEXT: [[READ:[a-z0-9_]+]] = lit.ref_load ([[PLACE]])
# CHECK: kgen.call ({{.*}}, [[READ]], {{.*}}) [] [callee: kgen.func_symbol <"Counts.__setitem__"
def a_place(mut counts: Counts, mut i: Int):
    counts[i] += rhs(i)


# A conversion is each accessor's own.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "a_conversion"
# CHECK-NOT: kgen.func_symbol <"Key.__init__"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Key.__init__"
# CHECK-NOT: kgen.func_symbol <"Key.__init__"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Keyed.__getitem__"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Key.__init__"
# CHECK-NOT: kgen.func_symbol <"Key.__init__"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Keyed.__setitem__"
# CHECK-NOT: kgen.func_symbol <"Key.__init__"
def a_conversion(mut keyed: Keyed, mut i: Int):
    keyed[i] += rhs(i)


# What a getter's collector gathers is converted where the pair is formed, and
# the setter's gathers that temporary.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "collected"
# CHECK: [[KEY:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Key.__init__"
# CHECK-NEXT: lit.ref_store ([[KEY]], [[SLOT:[a-z0-9_]+]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK-NOT: kgen.func_symbol <"Key.__init__"
# CHECK: mojito.ref_make ([[SLOT]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Gathered.__getitem__"
# CHECK-NOT: kgen.func_symbol <"Key.__init__"
# CHECK: mojito.ref_make ([[SLOT]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Gathered.__setitem__"
# CHECK-NOT: kgen.func_symbol <"Key.__init__"
def collected(mut gathered: Gathered, mut i: Int):
    gathered[i] += rhs(i)


# A display's elements are evaluated once, and each accessor constructs it at
# its own parameter.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "a_display"
# CHECK: [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"one"
# CHECK-NOT: kgen.func_symbol <"one"
# CHECK-NOT: kgen.func_symbol <"List.__init__
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK: lit.ref_store ([[ELEMENT]], {{.*}})
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"List.__init__
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Listed.__getitem__"
# CHECK: lit.ref_store ([[ELEMENT]], {{.*}})
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Array.__init__
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Span.__init__
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Listed.__setitem__"
# CHECK-NOT: kgen.func_symbol <"one"
def a_display(mut listed: Listed, mut i: Int):
    listed[[one(7)]] += rhs(i)
