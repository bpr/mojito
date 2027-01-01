# RUN: mojito import-mojo %s | FileCheck %s

# A `for` steps the iterator its `__iter__` returns: `__next__` is called in a
# `try` whose handler leaves the loop.

from std.memory import forget_deinit


# The iterator's slot is typed by the result of `__iter__`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "list_iterator"
# CHECK: lit.var_decl () [] [mojito_var: mojito.var <"$iterobj{{[0-9]+}}", false>{{.*}}-> (lit.ref <lit.struct <"__module$std$collections$list$_ListIter"
def list_iterator(xs: List[Int]) -> Int:
    var s = 0
    for x in xs:
        s += x
    return s


# A comprehension's iterator has a slot too.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "comprehension_iterator"
# CHECK: lit.var_decl () [] [mojito_var: mojito.var <"$iterobj{{[0-9]+}}", false>{{.*}}-> (lit.ref <lit.struct <"__module$std$collections$list$_ListIter"
def comprehension_iterator(l: List[Int]):
    var c = [x * 2 for x in l]
    print(c[1])


# Each clause of a comprehension binds its target in a scope of its own, so
# each has a slot apart from the outer `x` and from the other's.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "comprehension_targets"
# CHECK: [[X:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x"
# CHECK: [[FIRST:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x$shadow
# CHECK: [[SECOND:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x$shadow
# CHECK-NOT: mojito.var <"x$shadow
# CHECK: lit.ref_store ({{.*}}, [[X]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[X]])
# CHECK: lit.ref_store ({{.*}}, [[FIRST]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[X]])
# CHECK: lit.ref_load ([[FIRST]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[X]])
# CHECK: lit.ref_store ({{.*}}, [[SECOND]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[X]])
# CHECK: lit.ref_load ([[SECOND]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[X]])
def comprehension_targets():
    var x = 100
    var result = [x for x in range(2) for x in range(x + 1)]
    print(x, result)


# A clause's sequence target runs its statements first in each round, as a
# `for` statement's body does: the length check, then each element's read, then
# the rest of the clauses.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "clause_sequence_target"
# CHECK: [[RESULT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$comprehension{{[0-9]+}}", false>{{.*}}-> (lit.ref <lit.struct <"List"
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"List.__init__
# CHECK: hlcf.loop
# CHECK: kgen.call {{.*}}$check_list_length"
# CHECK: kgen.call {{.*}}"List.__getitem__
# CHECK: kgen.call {{.*}}"List.append
# CHECK: hlcf.continue
# CHECK: lit.load_consume ([[RESULT]])
def clause_sequence_target(rows: List[List[Int]]) raises -> List[Int]:
    return [first for [first, *_] in rows]


# A clause's temporary view holds the loans of what it views, so the source is
# live until the loop ends.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "clause_temporary_view"
# CHECK: [[VALUES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"values"
# CHECK: [[VIEW:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$iter{{[0-9]+}}", false>
# CHECK: mojito.loans_establish ([[VIEW]], [[VALUES]]
# CHECK: hlcf.loop
def clause_temporary_view():
    var values: List[Int] = [1, 2]
    var copied = [x for x in Span(values)]
    print(len(copied))


# `for x in l^` holds the source in a slot of its own, and `__iter__` moves it
# into its owned receiver.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "owned_iteration"
# CHECK: [[SOURCE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$iter{{[0-9]+}}", false>{{.*}}-> (lit.ref <lit.struct <"List"
# CHECK: [[ITERATOR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$iterobj{{[0-9]+}}", false>{{.*}}-> (lit.ref <lit.struct <"__module$std$collections$list$_ListIterOwned"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = lit.load_consume ([[SOURCE]]) [] [mojito_var_use: mojito.var_use <Move
# CHECK-NEXT: [[RESULT:[a-z0-9_]+]] = kgen.call ([[RECEIVER]]) [] [callee: kgen.func_symbol <"List.__iter__
# CHECK-NEXT: lit.ref_store ([[RESULT]], [[ITERATOR]])
def owned_iteration():
    var l: List[Int] = [3, 4]
    var s = 0
    for x in l^:
        s += x
    print(s)


@fieldwise_init
struct StopIteration:
    var marker: Int


@fieldwise_init
struct I:
    var current: Int
    var end: Int

    def __next__(mut self) raises StopIteration -> Int:
        if self.current >= self.end:
            raise StopIteration(0)
        var result = self.current
        self.current += 1
        return result


@fieldwise_init
struct C:
    var end: Int

    def __iter__(self) -> I:
        return I(0, self.end)


# The step raises the error its `__next__` declares, here the program's own
# `StopIteration`, module-qualified beside the library's, and returns its
# element, not a reference to it. The element is stored inside the `try`,
# whose handler leaves the loop once the iterator is exhausted.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "raising_next"
# CHECK: [[ITERATOR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$iterobj
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"value"
# CHECK: [[ERROR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$try_error{{[0-9]+}}", false>{{.*}}-> (lit.ref <lit.struct <"__module$$$main$$$StopIteration"
# CHECK: hlcf.loop
# CHECK: lit.try ()
# CHECK: [[NEXT:[a-z0-9_]+]] = mojito.ref_make ([[ITERATOR]])
# CHECK-NEXT: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call ([[NEXT]], [[ERROR]]) [] [callee: kgen.func_symbol <"I.__next__"{{.*}}-> (lit.struct <"Bool" []>, lit.struct <"SIMD" [Val(lit.struct <{{.*}}kgen.dtype_constant <int>
# CHECK-NEXT: hlcf.if ([[RAISED]])
# CHECK: lit.try_raise ()
# CHECK: lit.ref_store ([[ELEMENT]], [[YIELD:[a-z0-9_]+]]) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"SIMD" [Val(lit.struct <{{.*}}kgen.dtype_constant <int>
# CHECK-NEXT: lit.try_yield ()
# CHECK: hlcf.break ()
# CHECK: [[TAKEN:[a-z0-9_]+]] = lit.load_consume ([[YIELD]])
# CHECK-NEXT: lit.ref_store ([[TAKEN]], [[VALUE]])
def raising_next():
    for value in C(2):
        print(value)


# `range` is the library's own iterator: its element is the result of its
# raising `__next__`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "bounded_iterator"
# CHECK: [[ITERATOR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$iterobj
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"value"
# CHECK: [[ERROR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$try_error{{[0-9]+}}", false>{{.*}}-> (lit.ref <lit.struct <"__module$std$iter$StopIteration"
# CHECK: hlcf.loop
# CHECK: lit.try ()
# CHECK: [[NEXT:[a-z0-9_]+]] = mojito.ref_make ([[ITERATOR]])
# CHECK-NEXT: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call ([[NEXT]], [[ERROR]]) [] [callee: kgen.func_symbol <"__module$std$range$_ZeroStartingRange.__next__"{{.*}}-> (lit.struct <"Bool" []>, lit.struct <"SIMD" [Val(lit.struct <{{.*}}kgen.dtype_constant <int>
# CHECK-NEXT: hlcf.if ([[RAISED]])
# CHECK: lit.try_raise ()
# CHECK: lit.ref_store ([[ELEMENT]], [[YIELD:[a-z0-9_]+]]) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"SIMD" [Val(lit.struct <{{.*}}kgen.dtype_constant <int>
# CHECK-NEXT: lit.try_yield ()
# CHECK: hlcf.break ()
# CHECK: [[TAKEN:[a-z0-9_]+]] = lit.load_consume ([[YIELD]])
# CHECK-NEXT: lit.ref_store ([[TAKEN]], [[VALUE]])
def bounded_iterator():
    for value in range(2):
        print(value)


trait IteratorContract:
    comptime Element: Movable & Deinitable

    def __next__(mut self) raises StopIteration -> Self.Element:
        ...


trait IterableIteratorContract(IteratorContract):
    comptime Element: ImplicitlyCopyable & Deinitable & Writable

    def __iter__(ref self) -> Self:
        ...


# A call of an abstract `__next__` returns the element's value, and records
# that a witness returning a reference has its result copied.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "abstract_next"
# CHECK: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call_param {{.*}} kgen.get_witness <{{.*}}"IteratorContract", "__trait_dispatch.__next__$ov$"{{.*}}CopyIteratorReference({{.*}}-> (lit.struct <"Bool" []>, kgen.param <Assoc<{{.*}}"Element"
def abstract_next[
    I: IteratorContract & Deinitable
](var iterator: I) raises StopIteration -> I.Element:
    return iterator.__next__()


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "abstract_loop"
# CHECK: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call_param {{.*}} kgen.get_witness <{{.*}}"IteratorContract", "__trait_dispatch.__next__$ov$"{{.*}}CopyIteratorReference({{.*}}-> (lit.struct <"Bool" []>, kgen.param <Assoc<{{.*}}"Element"
def abstract_loop[
    I: IterableIteratorContract & Deinitable
](var iterator: I) raises StopIteration -> I.Element:
    for item in iterator:
        return item
    raise StopIteration(0)


# Over a bound the iterator's slot is typed by the bound's associated type.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "abstract_iterator"
# CHECK: lit.var_decl () [] [mojito_var: mojito.var <"$iterobj{{[0-9]+}}", false>{{.*}}-> (lit.ref <kgen.param <Assoc<{{.*}}"abstract_iterator", 0, "C"{{.*}}"IteratorType"
def abstract_iterator[C: Iterable](items: C) -> Int:
    var count = 0
    for var item in items:
        forget_deinit(item^)
        count += 1
    return count
