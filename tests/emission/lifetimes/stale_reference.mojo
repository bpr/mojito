# RUN: mojito import-mojo %s | FileCheck %s

# A reference into a list's elements, read after an `append` that may have
# moved them. The pin refuses this program ("use of invalidated interior
# reference"), and so does `check-lifetimes`, by what is read here, before it.
# A call reads its operands, then invalidates what it mutates, so one may pass
# a reference that it makes stale itself.


def peek(p: Pointer[List[Int], _]) -> Int:
    return p[][0]


# The binding borrows the list's `element` interior, `append` invalidates the
# list's interiors, and the read after it goes through the binding.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stale_reference"
# CHECK: [[VALUES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"values"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"first"
# CHECK: mojito.loans_establish ([[FIRST]], [[VALUES]], [[VALUES]]) {{.*}}mojito.loans <[<true, {{.*}}, Absent, Some[Interior(Known("element"))]>]>]
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]])
# CHECK: [[LIST:[a-z0-9_]+]] = mojito.ref_make ([[VALUES]])
# CHECK: {{.*}} = kgen.call ([[LIST]], {{.*}}) [] [callee: kgen.func_symbol <"List.append"
# CHECK-NEXT: mojito.interiors_invalidate ([[VALUES]]) [] [mojito_invalidate: mojito.invalidate <[], false>]
# CHECK-NOT: mojito.loans_establish
# CHECK: [[READ:[a-z0-9_]+]] = mojito.ref_make ([[FIRST]])
# CHECK: lit.ref_pack_create ([[READ]])
def stale_reference():
    var values: List[Int] = [10, 20, 30]
    ref first = values[0]
    values.append(4)
    print(first)


# A call mutates the origin its argument's type names mutably, though it takes
# the argument by `read`, and not an origin the type names immutably. `as_imm`
# takes the mutable pointer itself. The result is built in place in its `var`,
# ahead of the invalidation.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stale_through_a_carrier"
# CHECK: [[VALUES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"values"
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.as_imm"
# CHECK-NEXT: mojito.interiors_invalidate ([[VALUES]])
# CHECK-NEXT: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"peek"
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]])
# CHECK: [[WRITTEN:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"peek"
# CHECK-NEXT: lit.ref_store ([[WRITTEN]], {{.*}})
# CHECK-NEXT: mojito.interiors_invalidate ([[VALUES]]) [] [mojito_invalidate: mojito.invalidate <[], false>]
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]])
def stale_through_a_carrier():
    var values: List[Int] = [10, 20, 30]
    var read = peek(Pointer(to=values).as_imm())
    var written = peek(Pointer(to=values))
    print(read, written)


struct Shelf:
    var items: List[Int]

    def __init__(out self):
        self.items = [1, 2]

    def __getitem__(ref self, index: Int) -> ref[self.items] List[Int]:
        return self.items

    def row(ref self) -> ref[self.items] List[Int]:
        return self.items


def refill(mut items: List[Int]):
    items = [5]


# A store ends the interiors below the place it writes, once it has written it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stale_after_a_field_store"
# CHECK: [[SHELF:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"shelf"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"first"
# CHECK: mojito.loans_establish ([[FIRST]], [[SHELF]], [[SHELF]]) {{.*}}mojito.loans <[<true, {{.*}}, Absent, Some[Field("items"), Interior(Known("element"))]>]>]
# CHECK-NOT: mojito.interiors_invalidate ([[SHELF]])
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.load_consume (
# CHECK-NEXT: [[PLACE:[a-z0-9_]+]] = lit.ref_struct_ger ([[SHELF]]) [] [field: builtin.string "items"]
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[PLACE]])
# CHECK-NEXT: mojito.interiors_invalidate ([[SHELF]]) [] [mojito_invalidate: mojito.invalidate <[Field("items")], false>]
# CHECK-NOT: mojito.interiors_invalidate ([[SHELF]])
# CHECK-NOT: mojito.loans_establish ([[FIRST]]
# CHECK: [[READ:[a-z0-9_]+]] = mojito.ref_make ([[FIRST]])
# CHECK: lit.ref_pack_create ([[READ]])
def stale_after_a_field_store():
    var shelf = Shelf()
    ref first = shelf.items[0]
    shelf.items = [3]
    print(first)


# So through a getter's reference, held before the value is evaluated, which
# reads no value and ends nothing by itself.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stale_after_a_subscript_store"
# CHECK: [[SHELF:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"shelf"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"first"
# CHECK: mojito.loans_establish ([[FIRST]], [[SHELF]], [[SHELF]]) {{.*}}mojito.loans <[<true, {{.*}}, Absent, Some[Field("items"), Interior(Known("element"))]>]>]
# CHECK-NOT: mojito.interiors_invalidate ([[SHELF]])
# CHECK: [[PLACE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Shelf.__getitem__"
# CHECK-NEXT: lit.ref_store ([[PLACE]], [[HANDLE:[a-z0-9_]+]])
# CHECK-NOT: lit.ref_load ([[HANDLE]])
# CHECK-NOT: mojito.interiors_invalidate ([[SHELF]])
# CHECK-NOT: mojito.interiors_invalidate ([[SHELF]])
# CHECK: lit.ref_store ({{[^,]*}}, [[HANDLE]])
# CHECK-NEXT: mojito.interiors_invalidate ([[SHELF]]) [] [mojito_invalidate: mojito.invalidate <[Field("items")], false>]
# CHECK-NOT: mojito.interiors_invalidate ([[SHELF]])
# CHECK-NOT: mojito.loans_establish ([[FIRST]]
# CHECK: [[READ:[a-z0-9_]+]] = mojito.ref_make ([[FIRST]])
# CHECK: lit.ref_pack_create ([[READ]])
def stale_after_a_subscript_store():
    var shelf = Shelf()
    ref first = shelf.items[0]
    shelf[0] = [3]
    print(first)


# So through the reference a call returns, written through the slot it is held
# in.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stale_after_a_call_store"
# CHECK: [[SHELF:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"shelf"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"first"
# CHECK: mojito.loans_establish ([[FIRST]], [[SHELF]], [[SHELF]]) {{.*}}mojito.loans <[<true, {{.*}}, Absent, Some[Field("items"), Interior(Known("element"))]>]>]
# CHECK-NOT: mojito.interiors_invalidate ([[SHELF]])
# CHECK: [[PLACE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Shelf.row"
# CHECK: lit.ref_store ([[PLACE]], [[HANDLE:[a-z0-9_]+]])
# CHECK-NOT: lit.ref_load ([[HANDLE]])
# CHECK: lit.ref_store ({{[^,]*}}, [[HANDLE]])
# CHECK-NEXT: mojito.interiors_invalidate ([[SHELF]]) [] [mojito_invalidate: mojito.invalidate <[Field("items")], false>]
# CHECK-NOT: mojito.loans_establish ([[FIRST]]
# CHECK: [[READ:[a-z0-9_]+]] = mojito.ref_make ([[FIRST]])
# CHECK: lit.ref_pack_create ([[READ]])
def stale_after_a_call_store():
    var shelf = Shelf()
    ref first = shelf.items[0]
    shelf.row() = [3]
    print(first)


# An in-place operator's dunder ends them, and a `mut` argument's callee.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stale_after_an_operator"
# CHECK: [[SHELF:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"shelf"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"first"
# CHECK: mojito.loans_establish ([[FIRST]], [[SHELF]], [[SHELF]]) {{.*}}mojito.loans <[<true, {{.*}}, Absent, Some[Field("items"), Interior(Known("element"))]>]>]
# CHECK-NOT: mojito.interiors_invalidate ([[SHELF]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"List.__iadd__"
# CHECK-NEXT: mojito.interiors_invalidate ([[SHELF]]) [] [mojito_invalidate: mojito.invalidate <[Field("items")], false>]
# CHECK-NOT: mojito.interiors_invalidate ([[SHELF]])
# CHECK-NOT: mojito.loans_establish ([[FIRST]]
# CHECK: [[READ:[a-z0-9_]+]] = mojito.ref_make ([[FIRST]])
# CHECK: lit.ref_pack_create ([[READ]])
def stale_after_an_operator():
    var shelf = Shelf()
    ref first = shelf.items[0]
    shelf.items += [3]
    print(first)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stale_after_an_argument"
# CHECK: [[SHELF:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"shelf"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"first"
# CHECK: mojito.loans_establish ([[FIRST]], [[SHELF]], [[SHELF]]) {{.*}}mojito.loans <[<true, {{.*}}, Absent, Some[Field("items"), Interior(Known("element"))]>]>]
# CHECK-NOT: mojito.interiors_invalidate ([[SHELF]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"refill"
# CHECK-NEXT: mojito.interiors_invalidate ([[SHELF]]) [] [mojito_invalidate: mojito.invalidate <[Field("items")], false>]
# CHECK-NOT: mojito.interiors_invalidate ([[SHELF]])
# CHECK-NOT: mojito.loans_establish ([[FIRST]]
# CHECK: [[READ:[a-z0-9_]+]] = mojito.ref_make ([[FIRST]])
# CHECK: lit.ref_pack_create ([[READ]])
def stale_after_an_argument():
    var shelf = Shelf()
    ref first = shelf.items[0]
    refill(shelf.items)
    print(first)


struct Meter:
    var items: List[Int]

    def __init__(out self):
        self.items = [1, 2]

    def __getitem__(self, index: Int) -> Int:
        return self.items[index]

    def __setitem__(mut self, index: Int, value: Int):
        self.items[index] = value


# An accessor pair's setter ends them once, as the call it is: the store through
# the pair ends nothing of its own.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stale_after_a_setter"
# CHECK: [[METER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"meter"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"first"
# CHECK-NOT: mojito.interiors_invalidate ([[METER]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Meter.__setitem__"
# CHECK-NEXT: mojito.interiors_invalidate ([[METER]]) [] [mojito_invalidate: mojito.invalidate <[], false>]
# CHECK-NOT: mojito.interiors_invalidate ([[METER]])
# CHECK: [[READ:[a-z0-9_]+]] = mojito.ref_make ([[FIRST]])
# CHECK: lit.ref_pack_create ([[READ]])
def stale_after_a_setter():
    var meter = Meter()
    ref first = meter.items[0]
    meter[0] += 3
    print(first)
