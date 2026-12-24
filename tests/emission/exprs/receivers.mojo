# RUN: mojito import-mojo %s | FileCheck %s

# What a method call hands an owned receiver.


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
