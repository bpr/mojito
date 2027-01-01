# RUN: mojito import-mojo %s | FileCheck %s

# Compile-time expressions are parameter expressions of the ops that read
# them, and a function is lifted for one only where the check names it.


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "live_nested_def$g$ov$"
def live_nested_def() -> Int:
    def g() -> Int:
        return 41

    return g()


# A nested `def` no path reaches is not emitted.
# CHECK-NOT: "dead_nested_def$g$ov$"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "dead_nested_def"
# CHECK-NOT: "dead_nested_def$g$ov$"
def dead_nested_def(c: Bool) -> Int:
    var a = 1
    if c:
        return a

        def g() -> Int:
            return 41

        print(g())
    return 2


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "flag"
def flag[b: Bool]():
    print(b)


# A condition and a bracket argument spelling one expression hold one
# expression, which lifts no function: the call carries it in its callee
# alone, with no operand.
# CHECK-NOT: "$comptime$shared_expression$
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "shared_expression"
# CHECK: hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_expr <[[CONDITION:lt, .*__module\$std\$math\$math\$abs.*]]{{\]\]}}: <() -> ()>
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"flag", [Val(kgen.param_expr <[[CONDITION]])]> :
def shared_expression[n: Int]():
    comptime if abs(n) > 2:
        print("big")
    flag[abs(n) > 2]()


def pair[a: Int, b: Int]():
    print(a, b)


def skip[T: Intable, //, h: Int](x: T):
    print(h + Int(x))


# Each compile-time argument is named by the declaration it binds, whether
# written positionally or by keyword, in declaration order.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "argument_names"
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"pair", [Val(kgen.simd <1 : {{.*}}>), Val(kgen.simd <2 : {{.*}}>)]> {{.*}}[<Some("a"), false, Absent>, <Some("b"), false, Absent>]>]: <
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"pair", [Val(kgen.simd <3 : {{.*}}>), Val(kgen.simd <4 : {{.*}}>)]> {{.*}}[<Some("a"), false, Absent>, <Some("b"), false, Absent>]>]: <
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"skip", {{.*}}, [<Some("h"), false, Absent>]>]: <
def argument_names():
    pair[1, 2]()
    pair[b=4, a=3]()
    skip[5](1)


# Three conditions over binders lift no function.
# CHECK-NOT: "$comptime$binder_conditions$
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "binder_conditions"
# CHECK: hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_decl_ref <"binder_conditions", 0, "b"> : lit.struct <"Bool" []>]]
# CHECK-COUNT-2: hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_expr <{{.*}}kgen.param_decl_ref <"binder_conditions", 1, "n">
# CHECK-NOT: hlcf.comptime_if
def binder_conditions[b: Bool, n: Int]():
    comptime if b:
        print("b")
    comptime c = n > 2
    comptime if c:
        print("c")
    comptime if not c:
        print("not c")


# A `comptime for`'s initial value applies the function the check names, over
# the binders it reads: none for a closed one.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "$comptime$initials$c0"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "$comptime$initials$c1"
# CHECK-NOT: "$comptime$initials$
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "initials"
# CHECK: hlcf.comptime_for () [] [initial: kgen.param_expr <apply, [{{.*}}func_symbol <"$comptime$initials$c0", []> : {{.*}}]> : {{.*}}, hasNext:
# CHECK: hlcf.comptime_for () [] [initial: kgen.param_expr <apply, [{{.*}}func_symbol <"$comptime$initials$c1", []> : {{.*}}, kgen.param_decl_ref <"initials", 0, "n"> : {{.*}}]> : {{.*}}, hasNext:
def initials[n: Int]():
    comptime for i in range(3):
        print(i)
    comptime for j in range(n):
        print(j)


# A `comptime` name denotes a parameter expression, which a read materializes.
# It has no slot.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "name_operand"
# CHECK-NOT: lit.var_decl
# CHECK: [[N:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.param_decl_ref <"name_operand", 0, "w">
# CHECK-NOT: lit.var_decl
# CHECK: kgen.call ([[N]], {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"SIMD.__sub__"
# CHECK-NOT: lit.var_decl
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "materialized_root"
def name_operand[w: SIMDLength](x: SIMD[DType.int32, w]) -> Int:
    comptime n: Int = w
    return n - 1


# An aggregate one is materialized to a slot, which each `t[i]` reads once.
# CHECK: [[T:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"t"
# CHECK: [[READ:[a-z0-9_]+]] = lit.ref_load ([[T]]) {{.*}}<Copy, Some("Tuple.__copyinit__")
# CHECK-NEXT: lit.ref_store ([[READ]], {{[a-z0-9_]+}})
# CHECK-NOT: lit.ref_load ([[T]])
# CHECK: [[READ:[a-z0-9_]+]] = lit.ref_load ([[T]]) {{.*}}<Copy, Some("Tuple.__copyinit__")
# CHECK-NEXT: lit.ref_store ([[READ]], {{[a-z0-9_]+}})
# CHECK-NOT: lit.ref_load ([[T]])
# CHECK: hlcf.return
def materialized_root[n: Int]() -> Int:
    comptime t: Tuple[Int, Int] = {n, n * 2}
    return t[0] + t[1]


struct Pair:
    var x: Int
    var y: Int


# The names of a struct's fields read at an `Array` are the frozen `Array` of
# them, whose storage holds each as a `String`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "field_names"
# CHECK: kgen.param_constant {{.*}}lit.struct <["_array": pop.array <mojito.string <"x" : lit.struct <"__module$std$string$String" []>>, mojito.string <"y" : lit.struct <"__module$std$string$String" []>>> : pop.array <Known(2), lit.struct <"__module$std$string$String" []>>]> : lit.struct <"Array" [Ty(lit.struct <"__module$std$string$String" []>), {{.*}}]>, mojito_const_form: mojito.const_form <NameList(kgen.param_list <kgen.string >)>]
def field_names():
    var names = materialize[reflect[Pair].field_names()]()
    print(len(names))
