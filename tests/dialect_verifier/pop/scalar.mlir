builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>, mojito.index , mojito.index , lit.struct <"Bool" []>, kgen.string , kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>, kgen.dtype , kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(bool)>, builtin.integer i1, builtin.integer ui8) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled, Unspelled, Unspelled, Unspelled, Unspelled, Unspelled, Unspelled, Unspelled, Unspelled, Unspelled, Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>, <"x2", PosOrKw, NotVararg, Absent>, <"x3", PosOrKw, NotVararg, Absent>, <"x4", PosOrKw, NotVararg, Absent>, <"x5", PosOrKw, NotVararg, Absent>, <"x6", PosOrKw, NotVararg, Absent>, <"x7", PosOrKw, NotVararg, Absent>, <"x8", PosOrKw, NotVararg, Absent>, <"x9", PosOrKw, NotVararg, Absent>, <"x10", PosOrKw, NotVararg, Absent>, <"x11", PosOrKw, NotVararg, Absent>, <"x12", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>, mojito.index , mojito.index , lit.struct <"Bool" []>, kgen.string , kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>, kgen.dtype , kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(bool)>, builtin.integer i1, builtin.integer ui8) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, r1_v1: kgen.simd <Known(1), Known(float64)>, r2_v2: kgen.simd <Known(1), Known(float64)>, r3_v3: mojito.index , r4_v4: mojito.index , r5_v5: lit.struct <"Bool" []>, r6_v6: kgen.string , r7_v7: kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>, r8_v8: kgen.dtype , r9_v9: kgen.simd <Known(1), Known(int)>, r10_v10: kgen.simd <Known(1), Known(bool)>, r11_v11: builtin.integer i1, r12_v12: builtin.integer ui8) !0:
        r13_v13 = pop.add (r1_v1, r2_v2) [] [fastmathFlags: mojito.param <kgen.deferred  | Constant(MlirAttr("#pop.fmf<contract>"))>]: <(kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !1;
        r14_v14 = pop.sub (r1_v1, r2_v2) [] []: <(kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !2;
        r15_v15 = pop.mul (r1_v1, r2_v2) [] []: <(kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !3;
        r16_v16 = pop.div (r1_v1, r2_v2) [] []: <(kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !4;
        r17_v17 = pop.floordiv (r1_v1, r2_v2) [] []: <(kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !5;
        r18_v18 = pop.cmp (r1_v1, r2_v2) [] [pred: kgen.cmp_pred <Lt>]: <(kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(bool)>)> !6;
        r19_v19 = pop.cmp (r5_v5, r5_v5) [] [pred: kgen.cmp_pred <Eq>]: <(lit.struct <"Bool" []>, lit.struct <"Bool" []>) -> (lit.struct <"Bool" []>)> !7;
        r20_v20 = pop.shl (r9_v9, r9_v9) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
        r21_v21 = pop.shr (r9_v9, r9_v9) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        r22_v22 = pop.simd_and (r9_v9, r9_v9) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !10;
        r23_v23 = pop.simd_or (r9_v9, r9_v9) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !11;
        r24_v24 = pop.simd_xor (r9_v9, r9_v9) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !12;
        r25_v25 = index.add (r3_v3, r4_v4) [] []: <(mojito.index , mojito.index ) -> (mojito.index )> !13;
        r26_v26 = index.sub (r3_v3, r4_v4) [] []: <(mojito.index , mojito.index ) -> (mojito.index )> !14;
        r27_v27 = index.mul (r3_v3, r4_v4) [] []: <(mojito.index , mojito.index ) -> (mojito.index )> !15;
        r28_v28 = index.divs (r3_v3, r4_v4) [] []: <(mojito.index , mojito.index ) -> (mojito.index )> !16;
        r29_v29 = index.and (r3_v3, r4_v4) [] []: <(mojito.index , mojito.index ) -> (mojito.index )> !17;
        r30_v30 = index.shrs (r3_v3, r4_v4) [] []: <(mojito.index , mojito.index ) -> (mojito.index )> !18;
        r31_v31 = index.cmp (r3_v3, r4_v4) [] [pred: index.cmp_predicate <Slt>]: <(mojito.index , mojito.index ) -> (builtin.integer i1)> !19;
        r32_v32 = index.cmp (r3_v3, r4_v4) [] [pred: index.cmp_predicate <Ult>]: <(mojito.index , mojito.index ) -> (builtin.integer i1)> !20;
        r33_v33 = mojito.operator_call (r0_v0, r0_v0) [] [mojito_operator_call: mojito.operator_call <"<", "__lt__", Absent>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"Bool" []>)> !21;
        r34_v34 = pop.neg (r1_v1) [] []: <(kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !22;
        r35_v35 = mojito.not (r5_v5) [] []: <(lit.struct <"Bool" []>) -> (lit.struct <"Bool" []>)> !23;
        r36_v36 = pop.rem (r1_v1, r2_v2) [] []: <(kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !24;
        r37_v37 = pop.abs (r1_v1) [] []: <(kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !25;
        r38_v38 = pop.round (r1_v1) [] []: <(kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !26;
        r39_v39 = pop.floor (r1_v1) [] []: <(kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !27;
        r40_v40 = pop.ceil (r1_v1) [] []: <(kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !28;
        r41_v41 = pop.trunc (r1_v1) [] []: <(kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !29;
        r42_v42 = pop.fma (r1_v1, r2_v2, r2_v2) [] [fastmathFlags: mojito.param <kgen.deferred  | Constant(MlirAttr("#pop.fmf<contract>"))>]: <(kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !30;
        r43_v43 = pop.max (r1_v1, r2_v2) [] []: <(kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !31;
        r44_v44 = pop.min (r1_v1, r2_v2) [] []: <(kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !32;
        r45_v45 = pop.string_size (r6_v6) [] []: <(kgen.string ) -> (kgen.simd <Known(1), Known(int)>)> !33;
        r46_v46 = pop.string_address (r6_v6) [] []: <(kgen.string ) -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(0))>]>)>]>)>)]>)> !34;
        r47_v47 = pop.dtype_to_ui8 (r8_v8) [] []: <(kgen.dtype ) -> (builtin.integer ui8)> !35;
        r48_v48 = pop.dtype_from_ui8 (r12_v12) [] []: <(builtin.integer ui8) -> (kgen.dtype )> !36;
        r49_v49 = pop.pointer_to_index (r7_v7) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !37;
        r50_v50 = pop.offset (r7_v7, r9_v9) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !38;
        r51_v51 = pop.cast_to_builtin (r9_v9) [] []: <(kgen.simd <Known(1), Known(int)>) -> (mojito.index )> !39;
        r52_v52 = pop.cast_from_builtin (r11_v11) [] []: <(builtin.integer i1) -> (kgen.simd <Known(1), Known(bool)>)> !40;
        r53_v53 = pop.cast_from_builtin (r12_v12) [] []: <(builtin.integer ui8) -> (kgen.simd <Known(1), Known(uint8)>)> !41;
        r54_v54 = pop.select (r10_v10, r1_v1, r2_v2) [] []: <(kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(float64)>, kgen.simd <Known(1), Known(float64)>) -> (kgen.simd <Known(1), Known(float64)>)> !42;
        r55_v55 = pop.cast_to_builtin (r10_v10) [] []: <(kgen.simd <Known(1), Known(bool)>) -> (builtin.integer i1)> !43;
        r56_v56 = mojito.scalar_truth (r0_v0) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"Bool" []>)> !44;
        r57_v57 = mojito.scalar_truth (r1_v1) [] []: <(kgen.simd <Known(1), Known(float64)>) -> (lit.struct <"Bool" []>)> !45;
        r58_v58 = mojito.scalar_truth (r5_v5) [] []: <(lit.struct <"Bool" []>) -> (lit.struct <"Bool" []>)> !46;
        r59_v59 = index.floordivs (r3_v3, r4_v4) [] []: <(mojito.index , mojito.index ) -> (mojito.index )> !47;
        hlcf.return r0_v0
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0, r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11, r12]]
!1 = [builtin_given_names = builtin.given_names [r13]]
!2 = [builtin_given_names = builtin.given_names [r14]]
!3 = [builtin_given_names = builtin.given_names [r15]]
!4 = [builtin_given_names = builtin.given_names [r16]]
!5 = [builtin_given_names = builtin.given_names [r17]]
!6 = [builtin_given_names = builtin.given_names [r18]]
!7 = [builtin_given_names = builtin.given_names [r19]]
!8 = [builtin_given_names = builtin.given_names [r20]]
!9 = [builtin_given_names = builtin.given_names [r21]]
!10 = [builtin_given_names = builtin.given_names [r22]]
!11 = [builtin_given_names = builtin.given_names [r23]]
!12 = [builtin_given_names = builtin.given_names [r24]]
!13 = [builtin_given_names = builtin.given_names [r25]]
!14 = [builtin_given_names = builtin.given_names [r26]]
!15 = [builtin_given_names = builtin.given_names [r27]]
!16 = [builtin_given_names = builtin.given_names [r28]]
!17 = [builtin_given_names = builtin.given_names [r29]]
!18 = [builtin_given_names = builtin.given_names [r30]]
!19 = [builtin_given_names = builtin.given_names [r31]]
!20 = [builtin_given_names = builtin.given_names [r32]]
!21 = [builtin_given_names = builtin.given_names [r33]]
!22 = [builtin_given_names = builtin.given_names [r34]]
!23 = [builtin_given_names = builtin.given_names [r35]]
!24 = [builtin_given_names = builtin.given_names [r36]]
!25 = [builtin_given_names = builtin.given_names [r37]]
!26 = [builtin_given_names = builtin.given_names [r38]]
!27 = [builtin_given_names = builtin.given_names [r39]]
!28 = [builtin_given_names = builtin.given_names [r40]]
!29 = [builtin_given_names = builtin.given_names [r41]]
!30 = [builtin_given_names = builtin.given_names [r42]]
!31 = [builtin_given_names = builtin.given_names [r43]]
!32 = [builtin_given_names = builtin.given_names [r44]]
!33 = [builtin_given_names = builtin.given_names [r45]]
!34 = [builtin_given_names = builtin.given_names [r46]]
!35 = [builtin_given_names = builtin.given_names [r47]]
!36 = [builtin_given_names = builtin.given_names [r48]]
!37 = [builtin_given_names = builtin.given_names [r49]]
!38 = [builtin_given_names = builtin.given_names [r50]]
!39 = [builtin_given_names = builtin.given_names [r51]]
!40 = [builtin_given_names = builtin.given_names [r52]]
!41 = [builtin_given_names = builtin.given_names [r53]]
!42 = [builtin_given_names = builtin.given_names [r54]]
!43 = [builtin_given_names = builtin.given_names [r55]]
!44 = [builtin_given_names = builtin.given_names [r56]]
!45 = [builtin_given_names = builtin.given_names [r57]]
!46 = [builtin_given_names = builtin.given_names [r58]]
!47 = [builtin_given_names = builtin.given_names [r59]]
