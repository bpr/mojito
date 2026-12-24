# RUN: mojito import-mojo %s | FileCheck %s

# Subscripts and member accesses. A subscript is a call of the accessor its
# type declares, over the container's place; a member of a place projects it.

from std.collections.dict import Dict
from std.collections.set import Set
from std.memory.alloc import unsafe_alloc


# `in` borrows the container's place for `__contains__`, as each operand.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "membership"
# CHECK: [[VALUES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"values"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[VALUES]])
# CHECK-NEXT: kgen.call ([[RECEIVER]], {{.*}}) [] [callee: kgen.func_symbol <"Set.__contains__"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[VALUES]])
# CHECK-NEXT: kgen.call ([[RECEIVER]], {{.*}}) [] [callee: kgen.func_symbol <"Set.__contains__"
def membership() raises:
    var values: Set[_] = {1, 2}
    print(1 in values, 3 not in values)


# An element read is one call of the accessor the check resolved.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "array_element"
# CHECK: [[COPIED:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"copied"
# CHECK-NOT: kgen.func_symbol <"Array.__getitem__
# CHECK: [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Array.__getitem__$ov$Int"
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = lit.ref_load ([[ELEMENT]])
# CHECK-NEXT: [[COPY:[a-z0-9_]+]] = mojito.value_copy ([[VALUE]])
# CHECK-NEXT: lit.ref_store ([[COPY]], [[COPIED]])
# CHECK-NOT: kgen.func_symbol <"Array.__getitem__
def array_element():
    var values = [10]
    var copied: Int = values[0]
    print(copied)


def keep(value: Int) -> Int:
    return value


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "dict_elements"
# CHECK: [[COPIED:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"copied"
# CHECK: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Dict.__getitem__"
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.ref_load ([[ELEMENT]])
# CHECK-NEXT: [[COPY:[a-z0-9_]+]] = mojito.value_copy ([[VALUE]])
# CHECK-NEXT: lit.ref_store ([[COPY]], [[COPIED]])
# CHECK: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Dict.__getitem__"
# CHECK: lit.ref_store ([[ELEMENT]], [[HANDLE:[a-z0-9_]+]])
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.ref_load ([[HANDLE]])
# CHECK-NEXT: [[COPY:[a-z0-9_]+]] = mojito.value_copy ([[VALUE]])
# CHECK-NEXT: kgen.call ([[COPY]]) [] [callee: kgen.func_symbol <"keep"
# CHECK-NOT: kgen.func_symbol <"Dict.__getitem__"
def dict_elements() raises:
    var values = Dict[String, Int]()
    values["one"] = 10
    var copied: Int = values["one"]
    print(copied, keep(values["one"]))


@fieldwise_init
struct Item(Copyable, Movable):
    var value: Int


def bump(mut value: Int):
    value += 1


def observe(ref value: Int):
    print(value)


# A field of an element extends the reference the accessor returned: the
# accessor runs once for each subscript, before the field is projected, and
# the loan a `ref` of the field takes is of that field.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "element_field"
# CHECK: [[VALUES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"values"
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"field"
# CHECK: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Dict.__getitem__"
# CHECK: lit.ref_store ([[ELEMENT]], [[HANDLE:[a-z0-9_]+]])
# CHECK: [[PLACE:[a-z0-9_]+]] = lit.ref_struct_ger ([[HANDLE]]) [] [field: builtin.string "value"]
# CHECK-NEXT: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[PLACE]])
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[FIELD]])
# CHECK-NEXT: [[PLACE:[a-z0-9_]+]] = lit.ref_struct_ger ([[HANDLE]]) [] [field: builtin.string "value"]
# CHECK-NEXT: mojito.loans_establish ([[FIELD]], [[PLACE]], [[VALUES]])
# CHECK: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Dict.__getitem__"
# CHECK: lit.ref_store ([[ELEMENT]], [[HANDLE:[a-z0-9_]+]])
# CHECK: [[PLACE:[a-z0-9_]+]] = lit.ref_struct_ger ([[HANDLE]]) [] [field: builtin.string "value"]
# CHECK-NEXT: [[ARGUMENT:[a-z0-9_]+]] = mojito.ref_make ([[PLACE]])
# CHECK: kgen.call ([[ARGUMENT]]) [] [callee: kgen.func_symbol <"bump"
# CHECK: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Dict.__getitem__"
# CHECK: lit.ref_store ([[ELEMENT]], [[HANDLE:[a-z0-9_]+]])
# CHECK: [[PLACE:[a-z0-9_]+]] = lit.ref_struct_ger ([[HANDLE]]) [] [field: builtin.string "value"]
# CHECK-NEXT: [[ARGUMENT:[a-z0-9_]+]] = mojito.ref_make ([[PLACE]])
# CHECK: kgen.call ([[ARGUMENT]]) [] [callee: kgen.func_symbol <"observe"
# CHECK: kgen.func_symbol <"Dict.__getitem__"
# CHECK-NOT: kgen.func_symbol <"Dict.__getitem__"
def element_field() raises:
    var values = {"a": Item(10)}
    ref field = values["a"].value
    print(field)
    bump(values["a"].value)
    observe(values["a"].value)
    print(values["a"].value)


@fieldwise_init
struct Buffer(Copyable, Movable):
    var data: Pointer[Int, MutUntrackedOrigin]


@fieldwise_init
struct Cursor:
    var calls: Int

    def next(mut self) -> Int:
        self.calls += 1
        return 0


# The dynamic index of a projected pointer subscript is evaluated once, and
# the argument is the reference `Pointer`'s accessor returned over the `data`
# field, read through the `Dict` accessor's reference.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "element_pointer"
# CHECK: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Dict.__getitem__"
# CHECK: lit.ref_store ([[ELEMENT]], [[HANDLE:[a-z0-9_]+]])
# CHECK: [[PLACE:[a-z0-9_]+]] = lit.ref_struct_ger ([[HANDLE]]) [] [field: builtin.string "data"]
# CHECK-NEXT: [[DATA:[a-z0-9_]+]] = lit.ref_load ([[PLACE]])
# CHECK: [[INDEX:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Cursor.next"
# CHECK-NEXT: lit.ref_store ([[INDEX]], [[INDEX_SLOT:[a-z0-9_]+]])
# CHECK-NEXT: [[INDEX:[a-z0-9_]+]] = mojito.ref_make ([[INDEX_SLOT]])
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ([[DATA]], [[INDEX]]) [] [callee: kgen.func_symbol <"Pointer.__getitem__
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[HANDLE:[a-z0-9_]+]])
# CHECK: [[ARGUMENT:[a-z0-9_]+]] = mojito.ref_make ([[HANDLE]])
# CHECK: kgen.call ([[ARGUMENT]]) [] [callee: kgen.func_symbol <"bump"
# CHECK: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Dict.__getitem__"
# CHECK: lit.ref_store ([[ELEMENT]], [[HANDLE:[a-z0-9_]+]])
# CHECK: [[PLACE:[a-z0-9_]+]] = lit.ref_struct_ger ([[HANDLE]]) [] [field: builtin.string "data"]
# CHECK-NEXT: [[DATA:[a-z0-9_]+]] = lit.ref_load ([[PLACE]])
# CHECK: [[INDEX:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Cursor.next"
# CHECK-NEXT: lit.ref_store ([[INDEX]], [[INDEX_SLOT:[a-z0-9_]+]])
# CHECK-NEXT: [[INDEX:[a-z0-9_]+]] = mojito.ref_make ([[INDEX_SLOT]])
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ([[DATA]], [[INDEX]]) [] [callee: kgen.func_symbol <"Pointer.__getitem__
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[HANDLE:[a-z0-9_]+]])
# CHECK: [[ARGUMENT:[a-z0-9_]+]] = mojito.ref_make ([[HANDLE]])
# CHECK: kgen.call ([[ARGUMENT]]) [] [callee: kgen.func_symbol <"observe"
# CHECK-NOT: kgen.func_symbol <"Cursor.next"
def element_pointer(data: Pointer[Int, MutUntrackedOrigin]) raises:
    var values = {"a": Buffer(data)}
    var cursor = Cursor(0)
    bump(values["a"].data[cursor.next()])
    observe(values["a"].data[cursor.next()])


struct Counter:
    var value: Int

    def __init__(out self, value: Int):
        self.value = value

    def __getitem__(ref self, index: Int) -> Int:
        return self.value

    def __setitem__(mut self, index: Int, value: Int):
        self.value = value


def next_index() -> Int:
    return 0


def rhs() -> Int:
    return 5


# An augmented assignment evaluates the index, the right side, the getter, and
# the setter, in that order. The setter takes the getter's one index
# evaluation and addresses the place the getter did, with no reload between
# them, since a `ref self` getter only reads it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "augmented_subscript"
# CHECK: [[COUNTER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"counter"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[COUNTER]])
# CHECK-NEXT: [[INDEX:[a-z0-9_]+]] = kgen.call () [] [callee: kgen.func_symbol <"next_index"
# CHECK-NEXT: [[RHS:[a-z0-9_]+]] = kgen.call () [] [callee: kgen.func_symbol <"rhs"
# CHECK-NEXT: [[OLD:[a-z0-9_]+]] = kgen.call ([[RECEIVER]], [[INDEX]]) [] [callee: kgen.func_symbol <"Counter.__getitem__"
# CHECK-NEXT: lit.ref_store ([[OLD]], [[NEW:[a-z0-9_]+]])
# CHECK-NEXT: [[TARGET:[a-z0-9_]+]] = mojito.ref_make ([[NEW]])
# CHECK-NEXT: kgen.call ([[TARGET]], [[RHS]]) [] [callee: kgen.func_symbol <"SIMD.__iadd__"
# CHECK-NEXT: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[COUNTER]])
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = lit.ref_load ([[NEW]])
# CHECK: kgen.call ([[RECEIVER]], [[INDEX]], [[VALUE]]) [] [callee: kgen.func_symbol <"Counter.__setitem__"
def augmented_subscript():
    var counter = Counter(10)
    counter[next_index()] += rhs()
    print(counter.value)


struct Box:
    var value: Int
    var seen: Int

    def __init__(out self, value: Int, seen: Int):
        self.value = value
        self.seen = seen

    def __getitem__(self, mut index: Int) -> Int:
        index += 1
        return self.value

    def __setitem__(mut self, index: Int, value: Int):
        self.seen = index
        self.value = value


# A getter that writes its index has the setter read the index again.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "augmented_mutating_index"
# CHECK: [[INDEX:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"index"
# CHECK: [[ARGUMENT:[a-z0-9_]+]] = mojito.ref_make ([[INDEX]])
# CHECK: kgen.call ({{.*}}, [[ARGUMENT]]) [] [callee: kgen.func_symbol <"Box.__getitem__"
# CHECK: [[RELOADED:[a-z0-9_]+]] = lit.ref_load ([[INDEX]]) {{.*}} -> (lit.struct <"SIMD" [Val(<{{.*}}Dtype(int)
# CHECK: kgen.call ({{.*}}, [[RELOADED]], {{.*}}) [] [callee: kgen.func_symbol <"Box.__setitem__"
def augmented_mutating_index():
    var box = Box(40, -1)
    var index = 0
    box[index] += 2
    print(index, box.seen)


@fieldwise_init
struct P(Copyable):
    var x: Int


# `p.x = 1` stores through the place `p.x`, which carries its root's type and
# its own.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "member_write"
# CHECK: [[P:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"p"
# CHECK: [[X:[a-z0-9_]+]] = lit.ref_struct_ger ([[P]]) [] [field: builtin.string "x"]
# CHECK-NEXT: lit.ref_store ({{.*}}, [[X]]) [] [mojito_place: mojito.place <Some(lit.struct <"P" []>), Some(lit.struct <"SIMD" [Val(<{{.*}}Dtype(int){{.*}}), Absent>]
def member_write():
    var p = P(0)
    p.x = 1


# `xs[0] = 1` stores through the reference `Pointer`'s `__getitem__` returns.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "pointer_write"
# CHECK: [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__
# CHECK-NOT: kgen.func_symbol <"Pointer.__getitem__
# CHECK: lit.ref_store ({{.*}}, [[ELEMENT]])
# CHECK-NOT: kgen.func_symbol <"Pointer.__getitem__
def pointer_write(var xs: Pointer[Int, MutUntrackedOrigin]):
    xs[0] = 1


@fieldwise_init
struct Q(Copyable):
    var items: Pointer[P, MutUntrackedOrigin]


# `q.items[0].x = 1` calls the accessor on the place `q.items`, binds the
# reference it returns to a slot, and stores through `x` of that reference.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nested_write"
# CHECK: ^{{.*}}([[Q:[a-z0-9_]+]]: lit.ref <lit.struct <"Q"
# CHECK: [[ITEMS:[a-z0-9_]+]] = lit.ref_struct_ger ([[Q]]) [] [field: builtin.string "items"]
# CHECK-NEXT: [[POINTER:[a-z0-9_]+]] = lit.ref_load ([[ITEMS]])
# CHECK-NEXT: [[ELEMENT:[a-z0-9_]+]] = kgen.call ([[POINTER]], {{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__
# CHECK-NEXT: lit.ref_store ([[ELEMENT]], [[HANDLE:[a-z0-9_]+]])
# CHECK: [[X:[a-z0-9_]+]] = lit.ref_struct_ger ([[HANDLE]]) [] [field: builtin.string "x"]
# CHECK-NEXT: lit.ref_store ({{.*}}, [[X]]) [] [mojito_place: mojito.place <{{.*}}, Some({{[0-9]+}})>]
def nested_write(var q: Q):
    q.items[0].x = 1


# `x += 1` is `SIMD.__iadd__` over `x`'s own place, as upstream's in-place
# dunder mutates its receiver: the declaration is the one store.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "augmented_name"
# CHECK: [[X:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x"
# CHECK: lit.ref_store ({{.*}}, [[X]])
# CHECK-NEXT: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[X]])
# CHECK-NOT: lit.ref_store (
# CHECK: kgen.call ([[RECEIVER]], {{.*}}) [] [callee: kgen.func_symbol <"SIMD.__iadd__"
# CHECK-NOT: lit.ref_store (
def augmented_name():
    var x = 1
    x += 1


# `xs[0] += 1` calls the accessor once, and `__iadd__` writes through the
# reference it returned.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "augmented_pointer"
# CHECK: [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__
# CHECK-NEXT: lit.ref_store ([[ELEMENT]], [[HANDLE:[a-z0-9_]+]])
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[HANDLE]])
# CHECK: kgen.call ([[RECEIVER]], {{.*}}) [] [callee: kgen.func_symbol <"SIMD.__iadd__"
# CHECK-NOT: kgen.func_symbol <"Pointer.__getitem__
def augmented_pointer(var xs: Pointer[Int, MutUntrackedOrigin]):
    xs[0] += 1
