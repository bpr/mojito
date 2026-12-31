builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: kgen.is_struct_type <kgen.param_decl_ref <"f", 0, "T"> : kgen.type >]: <() -> (lit.struct <"Bool" []>)> !0;
        r1_v1 = kgen.param_constant () [] [value: kgen.struct_field_names <kgen.param_decl_ref <"f", 0, "T"> : kgen.type > : kgen.param_list <kgen.string >]: <() -> (kgen.param_list <kgen.string >)> !1;
        r2_v2 = kgen.param_constant () [] [value: kgen.struct_field_types <kgen.param_decl_ref <"f", 0, "T"> : kgen.type > : kgen.param_list <kgen.type >]: <() -> (kgen.param_list <kgen.type >)> !2;
        r3_v3 = kgen.param_constant () [] [value: kgen.struct_field_index_by_name <kgen.param_decl_ref <"f", 0, "T"> : kgen.type , mojito.param <kgen.string  | Constant(KgenString("x"))>>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !3;
        r4_v4 = kgen.param_constant () [] [value: kgen.struct_field_type_by_name <kgen.param_decl_ref <"f", 0, "T"> : kgen.type , mojito.param <kgen.string  | Constant(KgenString("x"))>> : kgen.type ]: <() -> (kgen.type )> !4;
        r5_v5 = kgen.param_constant () [] [value: kgen.get_type_name <kgen.param_decl_ref <"f", 0, "T"> : kgen.type , mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>>]: <() -> (kgen.string )> !5;
        r6_v6 = kgen.param_constant () [] [value: kgen.get_base_type_name <kgen.param_decl_ref <"f", 0, "T"> : kgen.type >]: <() -> (kgen.string )> !6;
        r7_v7 = kgen.param_constant () [] [value: kgen.param_decl_ref <"f", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !7;
        hlcf.return r7_v7
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0]]
!1 = [builtin_given_names = builtin.given_names [r1]]
!2 = [builtin_given_names = builtin.given_names [r2]]
!3 = [builtin_given_names = builtin.given_names [r3]]
!4 = [builtin_given_names = builtin.given_names [r4]]
!5 = [builtin_given_names = builtin.given_names [r5]]
!6 = [builtin_given_names = builtin.given_names [r6]]
!7 = [builtin_given_names = builtin.given_names [r7]]
