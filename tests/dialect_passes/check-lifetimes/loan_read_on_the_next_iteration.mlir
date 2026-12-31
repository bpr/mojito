builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        s0_v0 = lit.var_decl () [] [mojito_var: mojito.var <"values", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !0;
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"first", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !2;
        r9_v3 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !3;
        r10_v4 = mojito.loans_establish (s1_v1, s0_v0) [] [mojito_loans: mojito.loans <[<true, false, false, Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent, Absent>]>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !4;
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block3v1():
            hlcf.if (r9_v3) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block4v1():
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            }
            
            {
              ^block5v1():
                hlcf.yield () [] []: <() -> ()>
            };
            r12_v5 = lit.ref_load (s1_v1) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !5;
            hlcf.if (r9_v3) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block6v1():
                r11_v6 = lit.load_consume (s0_v0) [] [mojito_place: mojito.place <Some(lit.struct <"S" []>), Some(lit.struct <"S" []>), Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !6;
                lit.ref_store (r11_v6, s0_v0) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"S" []>), false>]: <(lit.struct <"S" []>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block7v1():
                hlcf.yield () [] []: <() -> ()>
            };
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        };
        hlcf.return r0_v2
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = [builtin_given_names = builtin.given_names [r0]]
!3 = [builtin_given_names = builtin.given_names [r9]]
!4 = [builtin_given_names = builtin.given_names [r10]]
!5 = [builtin_given_names = builtin.given_names [r12]]
!6 = [builtin_given_names = builtin.given_names [r11]]
