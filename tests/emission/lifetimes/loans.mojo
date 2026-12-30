# RUN: mojito import-mojo %s | FileCheck %s

# Which slot borrows which. A `mojito.loans_establish` names the borrowing slot
# and then the places it borrows, each loan mutable or not, over a whole place
# (`Absent, Absent`) or an interior of it. A `lit.ownership_use` holds an
# argument's loans until its call has run.

from std.iter import StopIteration


# `Pointer(to=x)` calls the declared initializer on `x`'s address, and `p`
# borrows the whole of `x` mutably. `p[0]` goes through the reference the
# pointer's own `__getitem__` returns, and never names `x`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "pointer_construction"
# CHECK: [[X:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x"
# CHECK: [[P:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"p"
# CHECK: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[X]])
# CHECK: [[POINTER:[a-z0-9_]+]] = kgen.call ([[ADDRESS]]) [] [callee: kgen.func_symbol <"Pointer.__init__$ov${{.*}}$kw$to"
# CHECK-NEXT: lit.ref_store ([[POINTER]], [[P]])
# CHECK-NEXT: {{.*}} = mojito.loans_establish ([[P]], [[X]]) {{.*}}mojito.loans <[<true, {{.*}}, Absent, Absent>], Absent>]
# CHECK-NOT: mojito.ref_make ([[X]])
# CHECK-NOT: lit.ref_load ([[X]])
# CHECK: [[LOADED:[a-z0-9_]+]] = lit.ref_load ([[P]])
# CHECK-NOT: mojito.ref_make ([[X]])
# CHECK-NOT: lit.ref_load ([[X]])
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ([[LOADED]], {{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[THROUGH:[a-z0-9_]+]])
# CHECK-NOT: mojito.ref_make ([[X]])
# CHECK-NOT: lit.ref_load ([[X]])
# CHECK: mojito.ref_make ([[THROUGH]])
# CHECK-NOT: mojito.ref_make ([[X]])
# CHECK-NOT: lit.ref_load ([[X]])
def pointer_construction():
    var x = 1
    var p = Pointer(to=x)
    print(p[0])


# A cast changes a pointer's origin, never its address: `p[]` goes through the
# reference `p` yields, and does not read `a`, the origin it was cast to.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "cast_pointer"
# CHECK: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a"
# CHECK: [[P:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"p"
# CHECK: [[THROUGH:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_ref_
# CHECK-NOT: mojito.ref_make ([[A]])
# CHECK-NOT: lit.ref_load ([[A]])
# CHECK: mojito.loans_establish ([[P]], [[A]])
# CHECK-NOT: mojito.ref_make ([[A]])
# CHECK-NOT: lit.ref_load ([[A]])
# CHECK: [[POINTER:[a-z0-9_]+]] = lit.ref_load ([[P]])
# CHECK-NEXT: [[REFERENCE:[a-z0-9_]+]] = kgen.call ([[POINTER]]) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[THROUGH]])
# CHECK-NOT: mojito.ref_make ([[A]])
# CHECK-NOT: lit.ref_load ([[A]])
# CHECK: mojito.ref_make ([[THROUGH]])
# CHECK-NOT: mojito.ref_make ([[A]])
# CHECK-NOT: lit.ref_load ([[A]])
def cast_pointer():
    var a = 1
    var b = 2
    var p = Pointer(to=b).unsafe_origin_cast[origin_of(a)]()
    print(p[])


@fieldwise_init
struct NumbersIter[o: Origin[mut=False]]:
    var src: Pointer[List[Int], Self.o]
    var index: Int

    def __next__(
        mut self,
    ) raises StopIteration -> ref[Self.o._get_owned_interior["element"]] Int:
        if self.index >= len(self.src[]):
            raise StopIteration()
        var r = self.index
        self.index += 1
        return self.src[][r]


struct Numbers:
    var items: List[Int]

    def __init__(out self):
        self.items = [0, 10, 20]

    def __iter__(ref self) -> NumbersIter[origin_of(self.items)]:
        ref items = self.items
        return NumbersIter(Pointer(to=items), 0)


# The loop holds its source by reference, never by a copy. That reference and
# the iterator borrow the elements of `nums` for the whole loop, the interior
# `__next__` returns a reference into. The loop's binding is such a reference
# and borrows the same interior. None borrows `nums` whole, which would conflict
# with the others.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "reference_iteration"
# CHECK: [[NUMS:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"nums"
# CHECK: [[SOURCE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$iter{{[0-9]+}}", true>]: <() -> (lit.ref <lit.ref <lit.struct <"Numbers"
# CHECK: [[ITERATOR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$iterobj
# CHECK: [[X:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x"
# CHECK-NOT: mojito.loans_establish ({{.*}}, Absent, Absent>
# CHECK: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[NUMS]])
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SOURCE]])
# CHECK-NEXT: {{.*}} = mojito.loans_establish ([[SOURCE]], [[NUMS]], [[NUMS]]) {{.*}}mojito.loans <[<false, {{.*}}, Absent, Some[Interior(Known("element"))]>], Absent>]
# CHECK-NOT: mojito.loans_establish ({{.*}}, Absent, Absent>
# CHECK: [[RESULT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Numbers.__iter__"
# CHECK-NEXT: lit.ref_store ([[RESULT]], [[ITERATOR]])
# CHECK-NEXT: {{.*}} = mojito.loans_establish ([[ITERATOR]], [[NUMS]], [[NUMS]]) {{.*}}mojito.loans <[<false, {{.*}}, Absent, Some[Interior(Known("element"))]>], Absent>]
# CHECK-NOT: mojito.loans_establish ({{.*}}, Absent, Absent>
# CHECK: hlcf.loop
# CHECK-NOT: mojito.loans_establish ({{.*}}, Absent, Absent>
# CHECK: mojito.loans_establish ([[X]], [[NUMS]], [[NUMS]]) {{.*}}mojito.loans <[<false, {{.*}}, Absent, Some[Interior(Known("element"))]>], Absent>]
# CHECK-NOT: mojito.loans_establish ({{.*}}, Absent, Absent>
def reference_iteration():
    var nums = Numbers()
    for x in nums:
        print(x)


# A comprehension's clause holds and borrows its source as the statement does.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "reference_comprehension"
# CHECK: [[NUMS:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"nums"
# CHECK: [[SOURCE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$compiter{{[0-9]+}}", true>]: <() -> (lit.ref <lit.ref <lit.struct <"Numbers"
# CHECK: [[ITERATOR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$compiterobj
# CHECK: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[NUMS]])
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SOURCE]])
# CHECK-NEXT: {{.*}} = mojito.loans_establish ([[SOURCE]], [[NUMS]], [[NUMS]]) {{.*}}mojito.loans <[<false, {{.*}}, Absent, Some[Interior(Known("element"))]>], Absent>]
# CHECK: [[RESULT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Numbers.__iter__"
# CHECK-NEXT: lit.ref_store ([[RESULT]], [[ITERATOR]])
# CHECK-NEXT: {{.*}} = mojito.loans_establish ([[ITERATOR]], [[NUMS]], [[NUMS]]) {{.*}}mojito.loans <[<false, {{.*}}, Absent, Some[Interior(Known("element"))]>], Absent>]
def reference_comprehension():
    var nums = Numbers()
    var doubled = [x * 2 for x in nums]
    print(len(doubled))


# So over a `List`, whose iterator is the library's.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "list_comprehension"
# CHECK: [[VALUES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"values"
# CHECK: [[SOURCE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$compiter{{[0-9]+}}", true>]: <() -> (lit.ref <lit.ref <lit.struct <"List"
# CHECK: [[ITERATOR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$compiterobj
# CHECK: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[VALUES]])
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SOURCE]])
# CHECK-NEXT: {{.*}} = mojito.loans_establish ([[SOURCE]], [[VALUES]], [[VALUES]]) {{.*}}mojito.loans <[<false, {{.*}}, Absent, Some[Interior(Known("element"))]>], Absent>]
# CHECK: [[RESULT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"List.__iter__
# CHECK-NEXT: lit.ref_store ([[RESULT]], [[ITERATOR]])
# CHECK-NEXT: {{.*}} = mojito.loans_establish ([[ITERATOR]], [[VALUES]], [[VALUES]]) {{.*}}mojito.loans <[<false, {{.*}}, Absent, Some[Interior(Known("element"))]>], Absent>]
def list_comprehension():
    var values: List[Int] = [1, 2, 3]
    var doubled = [x * 2 for x in values]
    print(len(doubled))


# The loop's source and its iterator borrow the elements of `values`. A store
# into one ends the borrows of what lies below that interior, not of the
# interior itself, and never those of `values` whole.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "mutated_source"
# CHECK: [[VALUES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"values"
# CHECK: [[SOURCE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$iter{{[0-9]+}}", true>]: <() -> (lit.ref <lit.ref <lit.struct <"List"
# CHECK: [[ITERATOR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$iterobj
# CHECK: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[VALUES]])
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SOURCE]])
# CHECK-NEXT: {{.*}} = mojito.loans_establish ([[SOURCE]], [[VALUES]], [[VALUES]]) {{.*}}mojito.loans <[<false, {{.*}}, Absent, Some[Interior(Known("element"))]>], Absent>]
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]]) {{.*}}mojito.invalidate <[],
# CHECK: {{.*}} = mojito.loans_establish ([[ITERATOR]], [[VALUES]], [[VALUES]]) {{.*}}mojito.loans <[<false, {{.*}}, Absent, Some[Interior(Known("element"))]>], Absent>]
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]]) {{.*}}mojito.invalidate <[],
# CHECK: mojito.interiors_invalidate ([[VALUES]]) {{.*}}mojito.invalidate <[Interior(Known("element"))], false>
# CHECK-NOT: mojito.interiors_invalidate ([[VALUES]]) {{.*}}mojito.invalidate <[],
def mutated_source():
    var values: List[Int] = [1, 2, 3]
    for value in values:
        print(value)
        if value == 1:
            values[1] = 9


# `for ref value` binds the reference the iterator's `__next__` returns, a
# mutable one, which borrows the elements. The loop counts no index.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "mutable_iteration"
# CHECK-NOT: mojito.var <"$refindex
# CHECK: [[VALUES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"values"
# CHECK-NOT: mojito.var <"$refindex
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"value", true>]: <() -> (lit.ref <lit.ref <{{.*}}Known("element")> : lit.origin <Known(true)>
# CHECK-NOT: mojito.var <"$refindex
# CHECK: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"__module$std$collections$list$_ListIter.__next__"{{.*}}-> (lit.struct <"Bool" []>, lit.ref <lit.struct <"SIMD"{{.*}}Known("element")> : lit.origin <Known(true)>
# CHECK: lit.ref_store ([[ELEMENT]], [[YIELD:[a-z0-9_]+]])
# CHECK: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[YIELD]])
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[VALUE]])
# CHECK-NEXT: {{.*}} = mojito.loans_establish ([[VALUE]], [[VALUES]], [[VALUES]]) {{.*}}Absent, Some[Interior(Known("element"))]>], Absent>]
def mutable_iteration():
    var values: List[Int] = [1, 2]
    for ref value in values:
        value += 1
    print(values[0])


# Over a `ref` row, the inner loop borrows the elements of the elements of
# `rows`, the owner a mutation would name, through the reference `row`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nested_iteration"
# CHECK: [[ROWS:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"rows"
# CHECK: [[OUTER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$iter{{[0-9]+}}", true>]
# CHECK: [[ROW:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"row", true>
# CHECK: [[INNER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$iter{{[0-9]+}}", true>]
# CHECK: mojito.loans_establish ([[OUTER]], [[ROWS]], [[ROWS]]) {{.*}}Absent, Some[Interior(Known("element"))]>], Absent>]
# CHECK: mojito.loans_establish ([[ROW]], [[ROWS]], [[ROWS]]) {{.*}}Absent, Some[Interior(Known("element"))]>], Absent>]
# CHECK: mojito.loans_establish ([[INNER]], [[ROW]], [[ROWS]]) {{.*}}Some[Interior(Known("element")), Interior(Known("element"))]>], Absent>]
def nested_iteration():
    var rows: List[List[Int]] = [[1, 2], [3, 4]]
    for ref row in rows:
        for x in row:
            print(x)


# A view built as an argument lives in a hidden slot that borrows its source,
# and the use after the call keeps the source alive through it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "method_argument"
# CHECK: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a"
# CHECK: [[ANCHOR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$arg_loan_
# CHECK: mojito.loans_establish ([[ANCHOR]], [[A]]
# CHECK-NOT: lit.ownership_use ([[ANCHOR]])
# CHECK: [[VIEW:[a-z0-9_]+]] = lit.ref_load ([[ANCHOR]])
# CHECK-NOT: lit.ownership_use ([[ANCHOR]])
# CHECK: kgen.call ({{.*}}, [[VIEW]]) [] [callee: kgen.func_symbol <"List.extend$
# CHECK: lit.ownership_use ([[ANCHOR]])
def method_argument():
    var a: List[Int] = [1, 2]
    var b = List[Int]()
    b.extend(Span(a))
    print(b[1])


struct Sum[A: Copyable & Movable & Deinitable, B: Copyable & Movable & Deinitable]:
    var first: Self.A
    var second: Self.B

    @staticmethod
    def sum(view: Span[Int, _]) -> Int:
        return len(view)


struct Tally[T: Copyable & Movable & Deinitable]:
    var seed: Self.T

    @staticmethod
    def total(view: Span[Int, _]) -> Int:
        return len(view)


# So does the argument of a static method, for a struct of two arguments and
# of one, which parses as a subscript.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "static_arguments"
# CHECK: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a"
# CHECK: [[B:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"b"
# CHECK: [[OVER_A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$arg_loan_
# CHECK: [[OVER_B:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$arg_loan_
# CHECK: mojito.loans_establish ([[OVER_A]], [[A]]
# CHECK-NOT: lit.ownership_use ([[OVER_A]])
# CHECK: [[VIEW:[a-z0-9_]+]] = lit.ref_load ([[OVER_A]])
# CHECK-NOT: lit.ownership_use ([[OVER_A]])
# CHECK: kgen.call ([[VIEW]]) [] [callee: kgen.func_symbol <"Sum.sum"
# CHECK: lit.ownership_use ([[OVER_A]])
# CHECK: mojito.loans_establish ([[OVER_B]], [[B]]
# CHECK-NOT: lit.ownership_use ([[OVER_B]])
# CHECK: [[VIEW:[a-z0-9_]+]] = lit.ref_load ([[OVER_B]])
# CHECK-NOT: lit.ownership_use ([[OVER_B]])
# CHECK: kgen.call ([[VIEW]]) [] [callee: kgen.func_symbol <"Tally.total"
# CHECK: lit.ownership_use ([[OVER_B]])
def static_arguments():
    var a: List[Int] = [1, 2, 3]
    print(Sum[Int, String].sum(Span(a)))
    var b: List[Int] = [4, 5]
    print(Tally[Int].total(Span(b)))


# The view the right operand of an `or` makes for a call is defined in that
# operand's region and is last used there. Nothing after the `or` names its
# slot, which is defined on one path only.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "short_circuit_argument"
# CHECK: [[VIEW:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"StringSpan"{{.*}}lit.interior_origin <
# CHECK-NOT: [[VIEW]]
# CHECK: = hlcf.if (
# CHECK-NOT: [[VIEW]]
# CHECK: hlcf.yield
# CHECK-NOT: [[VIEW]]
# CHECK: ^
# CHECK: mojito.loans_establish ([[VIEW]],
# CHECK: lit.ownership_use ([[VIEW]])
# CHECK: hlcf.yield
# CHECK-NOT: [[VIEW]]
def short_circuit_argument(p: String, n: Int) -> Bool:
    var separator = String("/")
    if n < 1 or String(p[byte=:1]) != separator:
        return True
    return False


# The iterator a view's `__iter__` returns borrows the view's own place beside
# what the view borrows, so it keeps the view alive.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stored_iterator"
# CHECK: [[XS:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"xs"
# CHECK: [[SP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"sp"
# CHECK: [[IT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"it"
# CHECK: mojito.loans_establish ([[IT]], [[XS]]{{.*}}, [[SP]], {{.*}}<false, {{[^<]*}}Some(lit.struct <"Span"{{.*}}Absent, Absent>], Absent>]
def stored_iterator():
    var xs: List[Int] = [1, 2, 3]
    var sp = Span(xs)
    var it = sp.__iter__()
    print(it.__len__())


def choose(
    ref left: List[Int], ref right: List[Int], flag: Bool
) -> ref[
    origin_of(left)._get_owned_interior["element"],
    origin_of(right)._get_owned_interior["element"]
] Int:
    if flag:
        return left[0]
    return right[0]


# A reference returned over a union of interiors borrows each of them.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "union_of_interiors"
# CHECK: [[LEFT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"left"
# CHECK: [[RIGHT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"right"
# CHECK: [[SELECTED:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"selected", true>
# CHECK: mojito.loans_establish ([[SELECTED]], [[LEFT]], [[RIGHT]], {{.*}}Some[Interior(Known("element"))]>, <{{.*}}Some[Interior(Known("element"))]>], Absent>]
def union_of_interiors():
    var left: List[Int] = [1]
    var right: List[Int] = [2]
    ref selected = choose(left, right, True)
    print(len(left), len(right))
    print(selected)


@fieldwise_init
struct Buf:
    var value: Int

    def view(ref self) -> Pointer[Int, origin_of(self)._subtree]:
        return Pointer(to=self.value).unsafe_origin_cast[
            origin_of(self)._subtree
        ]()


# A pointer over a subtree borrows all that lies below its place.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "subtree"
# CHECK: [[B:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"b"
# CHECK: [[P:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"p"
# CHECK: mojito.loans_establish ([[P]], [[B]], [[B]]) {{.*}}Absent, Some[Subtree]>], Absent>]
def subtree():
    var b = Buf(3)
    var p = b.view()
    print(p[])
