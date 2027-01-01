# RUN: mojito import-mojo %s | FileCheck %s

# Calls of values: a function read as one, a closure made at its use, a
# `def(...)` bound, and a parameter that is a function. What a call can apply
# at compile time is an attribute of its callee, never an operand.


def borrow[
    origin: Origin[mut=True]
](ref[origin] value: Int) -> ref[origin] Int:
    return value


# A function named with its origins is the constant of that instance, and a
# call through a variable holding it is indirect.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "function_value"
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"value"
# CHECK: [[FUNCTION:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"function"
# CHECK: [[RESULT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"result", true>]
# CHECK: [[INSTANCE:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.func_symbol <"borrow", [Origin<mojito.local_origin <{{[0-9]+}}> : lit.origin <Known(true)>>, Origin<mojito.local_origin <{{[0-9]+}}> : lit.origin <Known(true)>>]>
# CHECK-NEXT: lit.ref_store ([[INSTANCE]], [[FUNCTION]])
# CHECK-NEXT: [[CALLEE:[a-z0-9_]+]] = lit.ref_load ([[FUNCTION]])
# CHECK-NEXT: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[VALUE]])
# CHECK: [[RETURNED:[a-z0-9_]+]] = kgen.call_indirect ([[CALLEE]], [[REFERENCE]])
# CHECK: lit.ref_store ([[RETURNED]], [[RESULT]])
def function_value():
    var value = 40
    var function = borrow[origin_of(value)]
    ref result = function(value)
    result += 2


def pick[N: Int](x: Int = N) -> Int:
    return x


# The type of a function read as a value says whose default its argument takes,
# and what that function is applied to.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "held_default"
# CHECK: lit.var_decl () [] [mojito_var: mojito.var <"function"{{.*}}<"x", PosOrKw, NotVararg, Declared<"pick" [Val(kgen.param_decl_ref <"held_default", 0, "M">
def held_default[M: Int]() -> Int:
    var function = pick[M]
    return function()


def choose[
    origin: Origin[mut=True]
](ref[origin] value: Int) -> ref[origin] Int:
    return value


def choose[
    origin: Origin[mut=True]
](ref[origin] value: Float64) -> ref[origin] Float64:
    return value


# An origin spelled in a bracket is applied to the overload the call selects
# and has no run-time form: the call takes `value` alone, and nothing calls
# `origin_of`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "selected_overload"
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"value"
# CHECK-NOT: kgen.call (
# CHECK: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[VALUE]])
# CHECK-NOT: kgen.call (
# CHECK: kgen.call ([[REFERENCE]]) [] [callee: kgen.func_symbol <"choose$ov$Int", [Origin<mojito.local_origin <{{[0-9]+}}> : lit.origin <Known(true)>>, Origin<mojito.local_origin <{{[0-9]+}}> : lit.origin <Known(true)>>]{{.*}}mojito.call <Absent, Absent, [<Some("origin"), false, Absent>]>
def selected_overload():
    var value = 40
    ref selected = choose[origin_of(value)](value)
    selected += 2


# The type an overloaded function is stored at selects among them, and types
# the constant.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "contextual_overload"
# CHECK: [[FUNCTION:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"function"
# CHECK: [[INSTANCE:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.func_symbol <"choose$ov$Int", [Origin<mojito.local_origin <{{.*}} -> (kgen.func <builtin.function <(lit.ref <lit.struct <"SIMD" {{.*}}kgen.dtype_constant <int>{{.*}}, <[Ref], <false, true>
# CHECK-NEXT: lit.ref_store ([[INSTANCE]], [[FUNCTION]])
# CHECK-NEXT: [[CALLEE:[a-z0-9_]+]] = lit.ref_load ([[FUNCTION]])
# CHECK: kgen.call_indirect ([[CALLEE]], {{[a-z0-9_]+}})
def contextual_overload():
    var value = 40
    var function: def(
        ref[origin_of(value)] Int
    ) thin -> ref[origin_of(value)] Int = choose[origin_of(value)]
    ref selected = function(value)
    selected += 2


# A nested `def` that captures nothing has no slot. The bracket makes the
# closure where it stands, typed by the origin it applies.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nested_function_value"
# CHECK-NOT: mojito.var <"lend"
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"value"
# CHECK-NOT: mojito.var <"lend"
# CHECK: [[FUNCTION:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"function"
# CHECK-NOT: mojito.var <"lend"
# CHECK-NOT: kgen.param_constant {{.*}}kgen.func_symbol <
# CHECK: [[CLOSURE:[a-z0-9_]+]] = mojito.closure_make () [] [callee: kgen.func_symbol <"nested_function_value$lend$ov$Int", [Origin<mojito.local_origin <{{[0-9]+}}> : lit.origin <Known(true)>>, Origin<mojito.local_origin <{{[0-9]+}}> : lit.origin <Known(true)>>]{{.*}} -> (kgen.func <builtin.function <(lit.ref <{{.*}}, mojito.local_origin <{{[0-9]+}}> : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <{{.*}}, mojito.local_origin <{{[0-9]+}}> : lit.origin <Known(true)>, Known(0)>)>, <[Ref], <false, true>, <{{[0-9]+}}, Thin>>
# CHECK-NEXT: lit.ref_store ([[CLOSURE]], [[FUNCTION]])
# CHECK-NOT: kgen.param_constant {{.*}}kgen.func_symbol <
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nested_function_value$lend$ov$Int"
def nested_function_value():
    var value = 40

    def lend[
        origin: Origin[mut=True]
    ](ref[origin] item: Int) -> ref[origin] Int:
        return item

    var function = lend[origin_of(value)]
    ref result = function(value)
    result += 2


trait Pick:
    def pick[k: Int](self) -> Int:
        ...


# A bracket on a requirement called through a bound is an argument of its
# witness.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "bracket_through_a_bound"
# CHECK: ^{{.*}}([[T:[a-z0-9_]+]]: lit.ref <
# CHECK-NEXT: [[SELF:[a-z0-9_]+]] = mojito.ref_make ([[T]])
# CHECK-NEXT: {{.*}} = kgen.call_param ([[SELF]]) [] [callee: kgen.get_witness <{{.*}}, "Pick", "__trait_dispatch.pick$ov$$ct$k"{{.*}}[Val(kgen.simd <2 : {{.*}}>)]
def bracket_through_a_bound[T: Pick](t: T) -> Int:
    return t.pick[2]()


# A call through a `def(...)` bound is a call of the `__call__` it requires,
# on the value's address. The parameter keeps the bound it is declared with.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "bounded"
# CHECK: ^{{.*}}([[CALLBACK:[a-z0-9_]+]]: lit.ref <kgen.param <Binder<<"bounded", 0, "F"> [{{.*}}]; kgen.func <builtin.function <(lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <int>{{.*}}) -> (lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <int>{{.*}}>, [[VALUE:[a-z0-9_]+]]: lit.ref <
# CHECK-NOT: kgen.call_indirect
# CHECK: [[SELF:[a-z0-9_]+]] = mojito.ref_make ([[CALLBACK]])
# CHECK-NEXT: [[ARGUMENT:[a-z0-9_]+]] = lit.ref_load ([[VALUE]])
# CHECK-NEXT: {{.*}} = mojito.call_method ([[SELF]], [[ARGUMENT]]) [] [mojito_method_call: mojito.method_call <"__call__", Some("__trait_dispatch.__call__$ov$Int"){{.*}} -> (lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <int>
# CHECK-NOT: kgen.call_indirect
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Choose.__call__$ov$Bool"
def bounded[F: def(Int) -> Int](callback: F, value: Int) -> Int:
    return callback(value)


@fieldwise_init
struct Choose(def(Int) -> Int):
    def __call__(self, value: Bool) -> Int:
        return 0

    def __call__(self, value: Int) -> Int:
        return value + 1


# A call of a struct's value is a call of the `__call__` its operands select,
# a direct one. Only a function value is called indirectly.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "callable_struct"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"Choose"
# CHECK-NOT: kgen.call_indirect
# CHECK: [[SELF:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK: kgen.call ([[SELF]], {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"Choose.__call__$ov$Int"
# CHECK-NOT: kgen.call_indirect
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "callable_value"
# CHECK: ^{{.*}}([[CALLBACK:[a-z0-9_]+]]: lit.ref <kgen.func <
# CHECK: [[CALLEE:[a-z0-9_]+]] = lit.ref_load ([[CALLBACK]])
# CHECK: kgen.call_indirect ([[CALLEE]], {{[a-z0-9_]+}})
def callable_struct() -> Int:
    return Choose()(41)


def callable_value(callback: def(Int) thin -> Int) -> Int:
    return callback(41)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "runs"
def runs[f: def() thin -> Int]() -> Int:
    return f()


# A function parameter passed on in a bracket is an argument of the callee,
# whether that is a function or a function parameter too.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "forwarded_parameter"
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"runs", [Val(kgen.param_decl_ref <"forwarded_parameter", 0, "f"> : {{.*}})]
def forwarded_parameter[f: def() thin -> Int]() -> Int:
    return runs[f]()


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "forwarded_through_a_parameter"
# CHECK: [[CALLEE:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.param_decl_ref <"forwarded_through_a_parameter", 0, "F">
# CHECK: kgen.call_indirect ([[CALLEE]]) {{.*}}[Val(kgen.param_decl_ref <"forwarded_through_a_parameter", 1, "f"> : {{.*}})]
def forwarded_through_a_parameter[
    F: def[f: def() thin -> Int]() thin -> Int, f: def() thin -> Int
]() -> Int:
    return F[f]()


# A function parameter is read as a constant of its parameter, from no slot,
# and is no argument of the function.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "called_parameter"
# CHECK: ^{{[a-z0-9]+}}([[VALUE:[a-z0-9_]+]]: lit.ref <{{.*}}, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)
# CHECK-NOT: lit.var_decl
# CHECK: [[CALLEE:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.param_decl_ref <"called_parameter", 0, "callback">
# CHECK-NEXT: [[ARGUMENT:[a-z0-9_]+]] = lit.ref_load ([[VALUE]])
# CHECK-NEXT: kgen.call_indirect ([[CALLEE]], [[ARGUMENT]])
def called_parameter[callback: def(Int) thin -> Int](value: Int) -> Int:
    return callback(value)


# A call through a `def(...)` bound takes the default the bound declares for
# its parameter, not one an implementation declares.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "contract_default"
# CHECK: mojito.call_method ({{.*}}) [] [mojito_method_call: mojito.method_call <"__call__"{{.*}}<[<"n", PosOrKw, NotVararg, Value({{.*}}pop.int_literal <2>{{.*}}[Val(kgen.simd <2 : lit.struct <"SIMD" [{{.*}}]>>)]
def contract_default[F: def[n: Int = 2](Int) -> Int](f: F) -> Int:
    return f(40)


def labeled[U: Writable](label: U, value: Int):
    pass


# A function type owns its parameters by position, and one inside it names the
# enclosing one's a signature further out.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nested_contract"
# CHECK-SAME: Binder<<"$contract", 0, "U">{{.*}}Binder<<"$contract^1", 0, "T">
def nested_contract[
    f: def[T: Writable, g: def[U: Writable](U, T) thin -> None](
        T
    ) thin -> None
]():
    f[g=labeled](1)
