# RUN: mojito import-mojo %s | mojito opt -lower-semantic-cf -check-lifetimes | FileCheck %s

# Where a temporary lives, and where it dies: a memory-only one is bound to a
# `$call_result_tmp_` slot (upstream's `__call_result_tmp__`), its consumer
# reads or takes that slot, and `check-lifetimes` destroys what is left in it
# after the consumer. No value held in a register is destroyed whole here
# (`mojito.drop_reg`, `tests/dialect_passes/check-lifetimes` has one).

from std.utils import Variant


struct M(Copyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def consume(var self):
        pass

    def with_arg(var self, n: Int):
        pass


def show(s: M):
    pass


# `show(M(copy=a))` at `a`'s last use binds no read temporary and runs no
# copy: the call reads `a` where it lies, and `a` dies after it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copy_at_read_parameter"
# CHECK: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"M"
# CHECK-NOT: lit.ref_store ({{.*}}, [[TMP]])
# CHECK-NOT: mojito.value_copy
# CHECK: [[ARGUMENT:[a-z0-9_]+]] = mojito.ref_make ([[A]])
# CHECK-NEXT: kgen.call ([[ARGUMENT]]) [] [callee: kgen.func_symbol <"show"
# CHECK-NEXT: mojito.destroy ([[A]])
def copy_at_read_parameter():
    var a = M(1)
    show(M(copy=a))


# A copy of a value read again is made.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copy_of_a_live_value"
# CHECK: mojito.value_copy
def copy_of_a_live_value():
    var a = M(1)
    show(M(copy=a))
    show(a)


def count(xs: List[M]):
    pass


# `count([M(1)])` binds the display to its call-result slot, as a call result
# at a read parameter is: the call reads the slot, which dies after it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "display_at_read_parameter"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"List"
# CHECK: [[LIST:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"List.__init__
# CHECK-NEXT: lit.ref_store ([[LIST]], [[TMP]])
# CHECK-NOT: mojito.drop_reg
# CHECK: [[ARGUMENT:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: kgen.call ([[ARGUMENT]]) [] [callee: kgen.func_symbol <"count"
# CHECK-NEXT: [[DYING:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: kgen.call ([[DYING]]) [] [callee: kgen.func_symbol <"List.__deinit__"
# CHECK-NOT: mojito.drop_reg
def display_at_read_parameter():
    count([M(1)])


def take(var xs: List[M]):
    pass


# `take([M(1)])` into a `var` parameter takes the display's call-result slot
# by a forward; nothing reads the slot in place.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "display_at_owned_parameter"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"List"
# CHECK: lit.ref_store ({{.*}}, [[TMP]])
# CHECK-NOT: mojito.ref_make ([[TMP]])
# CHECK-NOT: lit.ref_load ([[TMP]])
# CHECK: [[ARGUMENT:[a-z0-9_]+]] = lit.load_consume ([[TMP]]) {{.*}}var_use <Forward,
# CHECK-NEXT: kgen.call ([[ARGUMENT]]) [] [callee: kgen.func_symbol <"take"
# CHECK-NOT: [[TMP]]
def display_at_owned_parameter():
    take([M(1)])


def strs() -> List[String]:
    return ["a", "b"]


# In `"b" in strs()` the `__contains__` receiver is a temporary: the call
# reads its slot beside its argument's, and it dies after the call.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "temporary_container"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"List"
# CHECK: [[LIST:[a-z0-9_]+]] = kgen.call () [] [callee: kgen.func_symbol <"strs"
# CHECK-NEXT: lit.ref_store ([[LIST]], [[TMP]])
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: [[ARGUMENT:[a-z0-9_]+]] = mojito.ref_make (
# CHECK-NEXT: kgen.call ([[RECEIVER]], [[ARGUMENT]]) [] [callee: kgen.func_symbol <"List.__contains__"
# CHECK: [[DYING:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: kgen.call ([[DYING]]) [] [callee: kgen.func_symbol <"List.__deinit__"
def temporary_container():
    print("b" in strs())


def make() -> Optional[M]:
    return Optional(M(1))


# `Bool(make())` reads its temporary argument from its call-result slot, which
# dies after the conversion.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "conversion_of_a_temporary"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"Optional"
# CHECK: [[OPTIONAL:[a-z0-9_]+]] = kgen.call () [] [callee: kgen.func_symbol <"make"
# CHECK-NEXT: lit.ref_store ([[OPTIONAL]], [[TMP]])
# CHECK-NEXT: [[ARGUMENT:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: kgen.call ([[ARGUMENT]]) [] [callee: kgen.func_symbol <"Bool.__init__
# CHECK-NEXT: [[DYING:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: kgen.call ([[DYING]]) [] [callee: kgen.func_symbol <"Optional.__deinit__"
def conversion_of_a_temporary():
    print(Bool(make()))


# `Bool(o)` over a named `o` reads `o` where it lies and binds no slot for it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "conversion_of_a_variable"
# CHECK: [[O:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"o"
# CHECK-NOT: lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"Optional"
# CHECK: [[ARGUMENT:[a-z0-9_]+]] = mojito.ref_make ([[O]])
# CHECK-NEXT: kgen.call ([[ARGUMENT]]) [] [callee: kgen.func_symbol <"Bool.__init__
def conversion_of_a_variable():
    var o = Optional(M(1))
    print(Bool(o))


def might(n: Int) raises -> Int:
    return n


# `M(copy=d).consume()` at `d`'s last use forwards `d` to the owned receiver.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copy_receiver_forwards"
# CHECK: [[D:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"d"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"M"
# CHECK-NOT: mojito.value_copy
# CHECK-NOT: lit.load_consume ([[TMP]])
# CHECK: [[RECEIVER:[a-z0-9_]+]] = lit.load_consume ([[D]]) {{.*}}var_use <Forward,
# CHECK-NEXT: kgen.call ([[RECEIVER]]) [] [callee: kgen.func_symbol <"M.consume"
# CHECK-NEXT: hlcf.return
def copy_receiver_forwards():
    var d = M(1)
    M(copy=d).consume()


# A raising argument after the receiver keeps a move of `c` into its
# call-result slot, which the call then forwards.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copy_receiver_moves"
# CHECK: [[C:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"c"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"M"
# CHECK-NOT: mojito.value_copy
# CHECK: [[MOVED:[a-z0-9_]+]] = lit.load_consume ([[C]]) {{.*}}var_use <Move,
# CHECK-NEXT: lit.ref_store ([[MOVED]], [[TMP]])
# CHECK-NOT: mojito.value_copy
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"might"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = lit.load_consume ([[TMP]]) {{.*}}var_use <Forward,
# CHECK: kgen.call ([[RECEIVER]], {{.*}}) [] [callee: kgen.func_symbol <"M.with_arg"
def copy_receiver_moves() raises:
    var c = M(2)
    M(copy=c).with_arg(might(3))


struct D(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __deinit__(deinit self):
        pass


def two(var a: D, n: Int):
    pass


def boom(n: Int) raises -> Int:
    raise Error("boom")


# `two(x^, boom(1))` forwards `x` after `boom` runs, right before `two`, and
# `two(D(7), boom(1))` binds the temporary to a call-result slot it forwards
# there too. Each `boom` call's error region destroys the slot it holds, so a
# raise in `boom` destroys both, and the `try` lists nothing.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "transfer_after_a_raising_operand"
# CHECK: [[X:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"D"
# CHECK: lit.try () [] [label: builtin.string "try<0>",
# CHECK: [[RAISED:[a-z0-9_]+]], {{.*}} = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"boom"
# CHECK-NEXT: hlcf.if ([[RAISED]])
# CHECK: [[DYING:[a-z0-9_]+]] = mojito.ref_make ([[X]])
# CHECK-NEXT: kgen.call ([[DYING]]) [] [callee: kgen.func_symbol <"D.__deinit__"
# CHECK: lit.try_raise
# CHECK-NOT: kgen.call (
# CHECK: [[ARGUMENT:[a-z0-9_]+]] = lit.load_consume ([[X]]) {{.*}}var_use <Forward,
# CHECK-NOT: kgen.call (
# CHECK: kgen.call ([[ARGUMENT]], {{.*}}) [] [callee: kgen.func_symbol <"two"
# CHECK: lit.ref_store ({{.*}}, [[TMP]])
# CHECK: [[RAISED:[a-z0-9_]+]], {{.*}} = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"boom"
# CHECK-NEXT: hlcf.if ([[RAISED]])
# CHECK: [[DYING:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: kgen.call ([[DYING]]) [] [callee: kgen.func_symbol <"D.__deinit__"
# CHECK: lit.try_raise
# CHECK-NOT: kgen.call (
# CHECK: [[ARGUMENT:[a-z0-9_]+]] = lit.load_consume ([[TMP]]) {{.*}}var_use <Forward,
# CHECK-NOT: kgen.call (
# CHECK: kgen.call ([[ARGUMENT]], {{.*}}) [] [callee: kgen.func_symbol <"two"
def transfer_after_a_raising_operand():
    var x = D(5)
    try:
        two(x^, boom(1))
        two(D(7), boom(1))
    except:
        pass


# A `ContiguousSlice` is memory-only, so the construction a slice literal
# bound to it is spelled as, positional or keyword, lives in a call-result
# slot the subscript reads in place.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "slice_literal"
# CHECK: [[POSITIONAL:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}$ContiguousSlice"
# CHECK: [[KEYWORD:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}$ContiguousSlice"
# CHECK: [[SLICE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"__module$std$builtin$builtin$slice$ContiguousSlice.__init__"
# CHECK-NEXT: lit.ref_store ([[SLICE]], [[POSITIONAL]])
# CHECK: [[INDEX:[a-z0-9_]+]] = mojito.ref_make ([[POSITIONAL]])
# CHECK: kgen.call ({{.*}}, [[INDEX]]) [] [callee: kgen.func_symbol <"List.__getitem__
# CHECK: [[SLICE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"__module$std$builtin$builtin$slice$ContiguousSlice.__init__"
# CHECK-NEXT: lit.ref_store ([[SLICE]], [[KEYWORD]])
# CHECK: [[INDEX:[a-z0-9_]+]] = mojito.ref_make ([[KEYWORD]])
# CHECK: kgen.call ({{.*}}, [[INDEX]]) [] [callee: kgen.func_symbol <"StringSpan.__getitem__
def slice_literal():
    var xs: List[Int] = [0, 1, 2, 3]
    print(len(xs[1:3]))
    var e = StringSpan("xyz")
    print(e[byte=1:3])


# `StridedSlice.__init__(other: Slice)` reads its source, so `s` is read where
# it lies, and the converted key lives in a call-result slot the subscript
# reads; no value of either type is destroyed whole.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "converted_key"
# CHECK: [[S:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"s"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}$StridedSlice"
# CHECK-NOT: var_use <Copy,
# CHECK-NOT: mojito.drop_reg
# CHECK: [[SOURCE:[a-z0-9_]+]] = mojito.ref_make ([[S]])
# CHECK-NEXT: [[KEY:[a-z0-9_]+]] = kgen.call ([[SOURCE]]) [] [callee: kgen.func_symbol <"__module$std$builtin$builtin$slice$StridedSlice.__init__
# CHECK-NEXT: lit.ref_store ([[KEY]], [[TMP]])
# CHECK: [[INDEX:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK: kgen.call ({{.*}}, [[INDEX]]) [] [callee: kgen.func_symbol <"List.__getitem__
# CHECK-NOT: var_use <Copy,
# CHECK-NOT: mojito.drop_reg
def converted_key():
    var xs: List[Int] = [0, 1, 2, 3, 4]
    var s = Slice(None, None, -1)
    print(xs[s])


trait Rel:
    def release(deinit self):
        ...


def pk[T: Rel & Movable](var x: T) -> T:
    return x^


# `^` over a temporary owned receiver hands the `deinit` method that
# temporary's call-result slot by reference, as upstream passes a `DeinitMem`
# operand.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "transferred_receiver"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}"transferred_receiver"
# CHECK: [[RESULT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"pk"
# CHECK-NEXT: lit.ref_store ([[RESULT]], [[TMP]])
# CHECK-NEXT: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: kgen.call_param ([[RECEIVER]]) [] [callee: kgen.get_witness <{{.*}}, "Rel", "__trait_dispatch.release$ov$"
def transferred_receiver[T: Rel & Movable](var x: T):
    pk(x^)^.release()


# `v.unwrap[Int]()` over an `ImplicitlyCopyable` `Variant` copies `v` into a
# call-result slot the `deinit` receiver references, as upstream passes the
# copy's temporary as the `DeinitMem` operand.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copied_receiver"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}$Variant"
# CHECK: lit.ref_store ({{.*}}, [[TMP]])
# CHECK-NEXT: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: kgen.call ([[RECEIVER]]) [] [callee: kgen.func_symbol <"__module$std$utils$variant$Variant.unwrap"
def copied_receiver():
    var v = Variant[Int, String](3)
    print(v.unwrap[Int]())


# `xs[::2]` returns a `List` through memory, so `print` reads it in its
# call-result slot, which dies after the call.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "slice_result"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"List"
# CHECK: [[RESULT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"List.__getitem__
# CHECK: lit.ref_store ([[RESULT]], [[TMP]])
# CHECK-NOT: mojito.drop_reg
# CHECK: "__module$std$io$io$print"
# CHECK: [[DYING:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: kgen.call ([[DYING]]) [] [callee: kgen.func_symbol <"List.__deinit__"
# CHECK-NOT: mojito.drop_reg
def slice_result():
    var xs: List[Int] = [0, 1, 2, 3]
    print(xs[::2])


# In `s = String(StringSpan(s))` the view borrows what the store replaces. It
# dies after the call and before the store into `s`, because upstream destroys
# the temporary at the call.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "assigned_over_its_source"
# CHECK: [[S:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"s"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"StringSpan"
# CHECK: [[VIEW:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"StringSpan.__init__$ov$String"
# CHECK-NEXT: lit.ref_store ([[VIEW]], [[TMP]])
# CHECK-NOT: mojito.destroy ([[TMP]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[S]])
# CHECK: [[NEW:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"__module$std$string$String.__init__$ov$$u2A$Ts
# CHECK-NOT: lit.ref_store ({{.*}}, [[S]])
# CHECK: mojito.destroy ([[TMP]])
# CHECK: lit.ref_store ([[NEW]], [[S]])
def assigned_over_its_source():
    var s = String("abc")
    s = String(StringSpan(s))
    print(s)


struct Adds(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __iadd__(mut self, rhs: Self):
        self.v += rhs.v


struct Lent(Movable):
    var first: Adds

    def __init__(out self, var first: Adds):
        self.first = first^

    def __getitem__(self, i: Int) -> Adds:
        return self.first.copy()

    def __setitem__(mut self, i: Int, value: Adds):
        self.first = value.copy()


# `l[0] += x` through `List`'s getter, which returns a reference, adds to the
# element through that reference and reads `x` where it lies. Neither is
# copied or moved.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "augmented_element"
# CHECK-NOT: "Adds.__copyinit__"
# CHECK-NOT: lit.load_consume
# CHECK: ^{{.*}}, [[X:[a-z0-9_]+]]: lit.ref <
# CHECK: [[HANDLE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_ref_{{.*}}, true>
# CHECK-NOT: "Adds.__copyinit__"
# CHECK-NOT: lit.load_consume
# CHECK: [[ELEMENT:[a-z0-9_]+]] = mojito.ref_make ([[HANDLE]])
# CHECK-NEXT: [[RHS:[a-z0-9_]+]] = mojito.ref_make ([[X]])
# CHECK-NOT: "Adds.__copyinit__"
# CHECK-NOT: lit.load_consume
# CHECK: kgen.call ([[ELEMENT]], [[RHS]]) [] [callee: kgen.func_symbol <"Adds.__iadd__"
# CHECK-NOT: "Adds.__copyinit__"
# CHECK-NOT: lit.load_consume
def augmented_element(mut l: List[Adds], x: Adds):
    l[0] += x


# A getter returning a value has its result added to in a call-result slot,
# which a setter's `read` value reads where it lies. It dies after the call.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "augmented_value"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"Adds"
# CHECK: [[GOT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Lent.__getitem__"
# CHECK-NEXT: lit.ref_store ([[GOT]], [[TMP]])
# CHECK-NOT: lit.load_consume ([[TMP]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Adds.__iadd__"
# CHECK-NOT: lit.load_consume ([[TMP]])
# CHECK: [[VALUE:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NOT: lit.load_consume ([[TMP]])
# CHECK: kgen.call ({{.*}}, [[VALUE]]) [] [callee: kgen.func_symbol <"Lent.__setitem__"
# CHECK-NEXT: mojito.destroy ([[TMP]])
def augmented_value(mut r: Lent, x: Adds):
    r[0] += x


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "show_element"
def show_element[T: Writable](x: T):
    print(x)


# A value of a pack element's type, known only per instance, is read where it
# lies too, by a `read` parameter and by `print`, whose pack holds its
# address. Nothing copies or moves it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "pack_element"
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"value"
# CHECK-NOT: lit.ref_load ([[VALUE]])
# CHECK-NOT: lit.load_consume ([[VALUE]])
# CHECK: lit.ref_store ({{.*}}, [[VALUE]])
# CHECK-NOT: lit.ref_load ([[VALUE]])
# CHECK-NOT: lit.load_consume ([[VALUE]])
# CHECK: [[PRINTED:[a-z0-9_]+]] = mojito.ref_make ([[VALUE]])
# CHECK-NOT: lit.ref_load ([[VALUE]])
# CHECK-NOT: lit.load_consume ([[VALUE]])
# CHECK: lit.ref_pack_create ([[PRINTED]])
# CHECK-NOT: lit.ref_load ([[VALUE]])
# CHECK-NOT: lit.load_consume ([[VALUE]])
# CHECK: [[SHOWN:[a-z0-9_]+]] = mojito.ref_make ([[VALUE]])
# CHECK-NEXT: {{.*}} = kgen.call ([[SHOWN]]) [] [callee: kgen.func_symbol <"show_element"
# CHECK-NEXT: mojito.destroy ([[VALUE]])
# CHECK-NOT: lit.ref_load ([[VALUE]])
# CHECK-NOT: lit.load_consume ([[VALUE]])
def pack_element[*Ts: Writable & Defaultable & Deinitable]():
    comptime for i in range(len(Ts)):
        comptime T = Ts[i]
        var value: T = T()
        print(value)
        show_element(value)
