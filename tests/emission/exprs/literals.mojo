# RUN: mojito import-mojo %s | FileCheck %s

# How a literal becomes a value of the type it is used at.

from std.collections.set import Set


# A literal wider than its type is kept whole up to its conversion, which
# wraps it. It converts at `Int`'s storage, and the `Int` is created over
# that, as `SIMD.__init__(IntLiteral)` does.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "wide_literal"
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"value"
# CHECK: [[LITERAL:[a-z0-9_]+]] = kgen.param_constant {{.*}}lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <18446744073709551623>)]>]
# CHECK-NEXT: [[STORAGE:[a-z0-9_]+]] = mojito.literal_materialize ([[LITERAL]]) [] []: <{{.*}} -> (kgen.simd <Known(1), Known(int)>)>
# CHECK-NEXT: [[INT:[a-z0-9_]+]] = kgen.struct_create ([[STORAGE]]) [] []: <{{.*}} -> (lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <int>{{.*}}<1: index>{{.*}}]>)>
# CHECK-NEXT: lit.ref_store ([[INT]], [[VALUE]])
def wide_literal():
    var value: Int = 18446744073709551623
    print(value)


# A literal at a vector type converts at the whole vector's storage, as
# upstream's `#pop.int_literal_convert` is typed at `Self._mlir_type`: no
# scalar is splatted.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "ones"
# CHECK: [[LANES:[a-z0-9_]+]] = mojito.literal_materialize ({{.*}}) [] []: <{{.*}} -> (kgen.simd <Known(4), Known(int32)>)>
# CHECK-NEXT: [[VECTOR:[a-z0-9_]+]] = kgen.struct_create ([[LANES]]) [] []: <{{.*}} -> (lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <int32>{{.*}}<4: index>{{.*}}]>)>
# CHECK-NEXT: hlcf.return [[VECTOR]]
def ones() -> SIMD[DType.int32, 4]:
    return 1


comptime THREE = 3


# A read of a literal constant is the literal, which its use converts as it
# does a written one: the constant has no type to convert at of its own.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "converted_constant"
# CHECK: [[LITERAL:[a-z0-9_]+]] = kgen.param_constant {{.*}}lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <3>)]>]
# CHECK-NEXT: [[LANES:[a-z0-9_]+]] = mojito.literal_materialize ([[LITERAL]]) [] []: <{{.*}} -> (kgen.simd <Expr({{.*}}"w"{{.*}}), Expr({{.*}}"dt"{{.*}})>)>
# CHECK-NEXT: [[VECTOR:[a-z0-9_]+]] = kgen.struct_create ([[LANES]]) [] []: <{{.*}} -> (lit.struct <"SIMD" [{{.*}}"dt"{{.*}}"w"{{.*}}]>)>
# CHECK-NEXT: hlcf.return [[VECTOR]]
def converted_constant[dt: DType, w: SIMDLength]() -> SIMD[dt, w]:
    return THREE


# A local `comptime` binding annotated with a vector holds the converted
# constant, and no `IntLiteral`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "annotated_constant"
# CHECK: [[THREES:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"threes"{{.*}} -> (lit.ref <lit.struct <"SIMD" [
# CHECK: [[LANES:[a-z0-9_]+]] = mojito.literal_materialize
# CHECK-NEXT: [[VECTOR:[a-z0-9_]+]] = kgen.struct_create ([[LANES]])
# CHECK-NEXT: lit.ref_store ([[VECTOR]], [[THREES]])
def annotated_constant[dt: DType, w: SIMDLength]() -> SIMD[dt, w]:
    comptime threes: SIMD[dt, w] = THREE
    return threes


def doubled(x: SIMD[DType.float64, 2] = 0.5) -> SIMD[DType.float64, 2]:
    return x * 2


# So does a literal default of a vector parameter.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "vector_default"
# CHECK: [[LANES:[a-z0-9_]+]] = mojito.literal_materialize ({{.*}}) [] []: <{{.*}} -> (kgen.simd <Known(2), Known(float64)>)>
# CHECK-NEXT: [[VECTOR:[a-z0-9_]+]] = kgen.struct_create ([[LANES]]) [] []: <{{.*}} -> (lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <float64>{{.*}}<2: index>{{.*}}]>)>
# CHECK-NEXT: {{.*}} = kgen.call ([[VECTOR]]) [] [callee: kgen.func_symbol <"doubled"
def vector_default():
    print(doubled())


# `UInt(7)`, `UInt()`, and `Float64(2.5)` bind the initializers `SIMD`
# declares for a literal and for no argument. The first two are
# `@always_inline("builtin")`, so each call folds to the constant it builds,
# as the pin's parser folds it. The `FloatLiteral` one stays a call, and no
# literal converts here.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "constructions"
# CHECK: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a"
# CHECK: [[B:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"b"
# CHECK: [[C:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"c"
# CHECK-NOT: mojito.literal_materialize
# CHECK-NOT: [] [callee: kgen.func_symbol <"SIMD.__init__
# CHECK: [[SEVEN:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.simd <7 : {{.*}}kgen.dtype_constant <uint>
# CHECK-NEXT: lit.ref_store ([[SEVEN]], [[A]])
# CHECK-NEXT: [[LITERAL:[a-z0-9_]+]] = kgen.param_constant {{.*}}lit.struct <[]> : lit.struct <"FloatLiteral" [Val(pop.float_literal <5|2>)]>]
# CHECK-NEXT: [[FLOAT:[a-z0-9_]+]] = kgen.call ([[LITERAL]]) [] [callee: kgen.func_symbol <"SIMD.__init__$ov$FloatLiteral"
# CHECK-NEXT: lit.ref_store ([[FLOAT]], [[B]])
# CHECK-NEXT: [[ZERO:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.simd <0 : {{.*}}kgen.dtype_constant <uint>
# CHECK-NEXT: lit.ref_store ([[ZERO]], [[C]])
# CHECK-NOT: mojito.literal_materialize
# CHECK-NOT: [] [callee: kgen.func_symbol <"SIMD.__init__
def constructions():
    var a = UInt(7)
    var b = Float64(2.5)
    var c = UInt()
    print(a, b, c)


# A `t"…"` is one call of `__make_tstring` over its segments and
# interpolations, the call the pin builds. The literal segment alone becomes
# a `String`: the `Int` stays an `Int`, and nothing is concatenated.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "template_string"
# CHECK-NOT: [] [callee: kgen.func_symbol <"__module$std$string$String.
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"__module$std$string$String.__init__$ov$StringLiteral$V$value$data", [Val(mojito.string <"answer=" : kgen.string >)]
# CHECK-NOT: [] [callee: kgen.func_symbol <"__module$std$string$String.
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"__module$std$format$tstring$__make_tstring", [{{.*}}Val(kgen.param_list <kgen.type <lit.struct <"__module$std$string$String" []>> : kgen.type , kgen.type <lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <int>
# CHECK-NOT: [] [callee: kgen.func_symbol <"__module$std$string$String.
def template_string():
    var value: Int = 42
    print(t"answer={value}")


# Every element, key, value, and bound converts where its literal stands, at
# `Int`'s storage.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "collection_literals"
# CHECK-NOT: mojito.literal_materialize
# CHECK-COUNT-5: mojito.literal_materialize ({{.*}}) [] []: <{{.*}}pop.int_literal <18446744073709551616>{{.*}} -> (kgen.simd <Known(1), Known(int)>)>
# CHECK-NOT: mojito.literal_materialize
def collection_literals():
    var xs: List[Int] = [18446744073709551616]
    var unique: Set[Int] = {18446744073709551616}
    var table: Dict[Int, Int] = {18446744073709551616: 18446744073709551616}
    for i in range(18446744073709551616):
        pass
