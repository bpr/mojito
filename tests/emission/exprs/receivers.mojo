# RUN: mojito import-mojo %s | FileCheck %s

# What a method call hands its receiver.


# `Tuple`'s `reverse` and `concat` take `deinit self`, and an implicit copy of
# a register-passable tuple is the owned value they take, as upstream passes
# it: neither call consumes the variable it copied.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copied_tuples"
# CHECK: [[PAIR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"pair"
# CHECK: [[SUFFIX:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"suffix"
# CHECK: [[JOINED:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"joined"
# CHECK-NOT: lit.load_consume ([[PAIR]])
# CHECK-NOT: lit.load_consume ([[SUFFIX]])
# CHECK: [[COPY:[a-z0-9_]+]] = lit.ref_load ([[PAIR]]) [] [mojito_var_use: mojito.var_use <Copy
# CHECK-NEXT: {{.*}} = kgen.call ([[COPY]]) [] [callee: kgen.func_symbol <"Tuple.reverse"
# CHECK: [[COPY:[a-z0-9_]+]] = lit.ref_load ([[PAIR]]) [] [mojito_var_use: mojito.var_use <Copy
# CHECK-NEXT: [[OTHER:[a-z0-9_]+]] = lit.ref_load ([[SUFFIX]]) [] [mojito_var_use: mojito.var_use <Copy
# CHECK-NEXT: [[RESULT:[a-z0-9_]+]] = kgen.call ([[COPY]], [[OTHER]]) [] [callee: kgen.func_symbol <"Tuple.concat"
# CHECK-NEXT: lit.ref_store ([[RESULT]], [[JOINED]])
# CHECK-NOT: lit.load_consume ([[PAIR]])
# CHECK-NOT: lit.load_consume ([[SUFFIX]])
def copied_tuples():
    var pair = Tuple(1, 2)
    var suffix = Tuple(3)
    var reversed = pair.reverse()
    var joined = pair.concat(suffix)
    print(pair, suffix, reversed, joined)


struct Counter(Movable):
    var value: Int

    def __init__(out self, value: Int):
        self.value = value

    def take_param[n: Int](deinit self) -> Int:
        return self.value + n


# `counter^.take_param[2]()` passes the memory-only `deinit` receiver by
# reference to `counter`, as the unparameterized `counter^.take()` does: the
# call consumes the storage, with no forwarded copy of it in a register.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "transferred_receiver"
# CHECK: [[COUNTER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"counter"
# CHECK-NOT: lit.load_consume ([[COUNTER]])
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[COUNTER]])
# CHECK-NEXT: kgen.call ([[RECEIVER]]) [] [callee: kgen.func_symbol <"Counter.take_param", [Val({{.*}} : kgen.generator
# CHECK-NOT: lit.load_consume ([[COUNTER]])
def transferred_receiver():
    var counter = Counter(40)
    print(counter^.take_param[2]())


@fieldwise_init
struct CopiedCounter(ImplicitlyCopyable):
    var value: Int

    def take_param[n: Int](deinit self) -> Int:
        return self.value + n


# An implicit copy of a memory-only receiver lives in a call-result slot the
# `deinit` receiver consumes, never in `counter`'s place.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copied_receiver"
# CHECK: [[COUNTER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"counter"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"CopiedCounter"
# CHECK-NOT: lit.load_consume ([[COUNTER]])
# CHECK: [[COPY:[a-z0-9_]+]] = lit.ref_load ([[COUNTER]]) [] [mojito_var_use: mojito.var_use <Copy
# CHECK-NEXT: lit.ref_store ([[COPY]], [[TMP]])
# CHECK-NEXT: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: kgen.call ([[RECEIVER]]) [] [callee: kgen.func_symbol <"CopiedCounter.take_param", [Val({{.*}} : kgen.generator
# CHECK-NOT: lit.load_consume ([[COUNTER]])
def copied_receiver():
    var counter = CopiedCounter(40)
    print(counter.take_param[2]())
    print(counter.value)


# A call of a requirement through a bound raises the error the requirement
# declares: its flag comes before its result, and its error goes to a slot it
# takes last.
trait Fallible:
    def run(self) raises -> Int:
        ...


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "invoke"
# CHECK: ^{{.*}}([[VALUE:[a-z0-9_]+]]: lit.ref <
# CHECK: [[ERROR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$error",{{.*}}lit.ref <lit.struct <"Error" []>
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[VALUE]])
# CHECK-NEXT: [[RAISED:[a-z0-9_]+]], [[RESULT:[a-z0-9_]+]] = kgen.call_param ([[RECEIVER]], [[ERROR]]) [] [callee: kgen.get_witness <{{.*}}, "Fallible", "__trait_dispatch.run$ov$"{{.*}}-> (lit.struct <"Bool" []>, lit.struct <"SIMD"
# CHECK-NEXT: hlcf.if ([[RAISED]])
# CHECK: lit.error_return
# CHECK: hlcf.return [[RESULT]]
def invoke[T: Fallible](value: T) raises -> Int:
    return value.run()


struct Big(Copyable, Movable):
    var a: Int
    var b: String

    def __init__(out self, a: Int):
        self.a = a
        self.b = String("x")

    def show(self) -> Int:
        return self.a

    def add(mut self, other: Big):
        self.a += other.a

    def take(var self) -> Int:
        return self.a


@fieldwise_init
struct Small(TrivialRegisterPassable):
    var x: Int

    def get(self) -> Int:
        return self.x


# A method's receiver is an operand like any other. A `mut` one and a
# memory-only `read` one are the address of the caller's storage, a
# register-passable `read` one is loaded, and an owned `var` one is taken out
# of its place.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "receiver_conventions"
# CHECK: [[P:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"p"
# CHECK: [[Q:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"q"
# CHECK: [[R:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"r"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[P]])
# CHECK-NEXT: [[OTHER:[a-z0-9_]+]] = mojito.ref_make ([[Q]])
# CHECK: kgen.call ([[RECEIVER]], [[OTHER]]) [] [callee: kgen.func_symbol <"Big.add"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[P]])
# CHECK-NEXT: {{.*}} = kgen.call ([[RECEIVER]]) [] [callee: kgen.func_symbol <"Big.show"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = lit.ref_load ([[R]])
# CHECK-NEXT: {{.*}} = kgen.call ([[RECEIVER]]) [] [callee: kgen.func_symbol <"Small.get"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = lit.load_consume ([[P]]) {{.*}}var_use <Forward,
# CHECK-NEXT: {{.*}} = kgen.call ([[RECEIVER]]) [] [callee: kgen.func_symbol <"Big.take"
def receiver_conventions():
    var p = Big(1)
    var q = Big(2)
    var r = Small(3)
    p.add(q)
    print(p.show())
    print(r.get())
    print(p^.take())


# A temporary at a `read` receiver is the address of its call-result slot.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "temporary_receiver"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"Big"
# CHECK: [[BIG:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Big.__init__"
# CHECK-NEXT: lit.ref_store ([[BIG]], [[TMP]])
# CHECK-NEXT: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: {{.*}} = kgen.call ([[RECEIVER]]) [] [callee: kgen.func_symbol <"Big.show"
def temporary_receiver() -> Int:
    return Big(5).show()


trait Shower:
    def show(self) -> Int:
        ...

    def take(self, other: Self) -> Int:
        ...

    def bump(mut self):
        ...


# A call through a bound passes its operands as the requirement declares them,
# all of them by address here.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "requirement_operands"
# CHECK: ^{{.*}}([[X:[a-z0-9_]+]]: lit.ref <{{.*}}, [[Y:[a-z0-9_]+]]: lit.ref <
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[X]])
# CHECK: kgen.call_param ([[RECEIVER]]) [] [callee: kgen.get_witness <{{.*}}, "Shower", "__trait_dispatch.bump$ov$"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[X]])
# CHECK-NEXT: {{.*}} = kgen.call_param ([[RECEIVER]]) [] [callee: kgen.get_witness <{{.*}}, "Shower", "__trait_dispatch.show$ov$"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[X]])
# CHECK-NEXT: [[OTHER:[a-z0-9_]+]] = mojito.ref_make ([[Y]])
# CHECK-NEXT: {{.*}} = kgen.call_param ([[RECEIVER]], [[OTHER]]) [] [callee: kgen.get_witness <{{.*}}, "Shower", "__trait_dispatch.take$ov$Self"
def requirement_operands[T: Shower](mut x: T, y: T) -> Int:
    x.bump()
    return x.show() + x.take(y)


# A bound a register-passable type may meet passes its receiver by address too,
# for the elaborator to load.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "convertible_receiver"
# CHECK: ^{{.*}}([[X:[a-z0-9_]+]]: lit.ref <
# CHECK-NEXT: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[X]])
# CHECK-NEXT: {{.*}} = kgen.call_param ([[RECEIVER]]) [] [callee: kgen.get_witness <{{.*}}, "Intable", "__trait_dispatch.__int__$ov$"
def convertible_receiver[T: Intable](x: T) -> Int:
    return x.__int__()


trait Named(Copyable):
    pass


# So does `copy`, which `Copyable` declares: the witness names that trait,
# through whichever one that refines it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copied_by_copyable"
# CHECK: ^{{.*}}([[A:[a-z0-9_]+]]: lit.ref <
# CHECK-NEXT: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[A]])
# CHECK-NEXT: {{.*}} = kgen.call_param ([[RECEIVER]]) [] [callee: kgen.get_witness <{{.*}}, "Copyable", "__trait_dispatch.copy$ov$"
def copied_by_copyable[T: Copyable](a: T) -> T:
    return a.copy()


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copied_by_implicitly_copyable"
# CHECK: ^{{.*}}([[A:[a-z0-9_]+]]: lit.ref <
# CHECK-NEXT: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[A]])
# CHECK-NEXT: {{.*}} = kgen.call_param ([[RECEIVER]]) [] [callee: kgen.get_witness <{{.*}}, "Copyable", "__trait_dispatch.copy$ov$"
def copied_by_implicitly_copyable[T: ImplicitlyCopyable](a: T) -> T:
    return a.copy()


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copied_by_named"
# CHECK: ^{{.*}}([[A:[a-z0-9_]+]]: lit.ref <
# CHECK-NEXT: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[A]])
# CHECK-NEXT: {{.*}} = kgen.call_param ([[RECEIVER]]) [] [callee: kgen.get_witness <{{.*}}, "Copyable", "__trait_dispatch.copy$ov$"
def copied_by_named[T: Named](a: T) -> T:
    return a.copy()


# `T(copy=x)` calls the copy initializer `Copyable` declares, whose source is
# such an address.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "constructed_copy"
# CHECK: ^{{.*}}([[X:[a-z0-9_]+]]: lit.ref <
# CHECK-NEXT: [[SOURCE:[a-z0-9_]+]] = mojito.ref_make ([[X]])
# CHECK-NEXT: {{.*}} = kgen.call_param ([[SOURCE]]) [] [callee: kgen.get_witness <{{.*}}, "Copyable", "__trait_dispatch.__init__$ov$Self$kw$copy"
def constructed_copy[T: Copyable & Movable](x: T) -> T:
    return T(copy=x)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "constructed_copy_by_named"
# CHECK: ^{{.*}}([[X:[a-z0-9_]+]]: lit.ref <
# CHECK-NEXT: [[SOURCE:[a-z0-9_]+]] = mojito.ref_make ([[X]])
# CHECK-NEXT: {{.*}} = kgen.call_param ([[SOURCE]]) [] [callee: kgen.get_witness <{{.*}}, "Copyable", "__trait_dispatch.__init__$ov$Self$kw$copy"
def constructed_copy_by_named[T: Named](x: T) -> T:
    return T(copy=x)
