builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier int_lanes, mojito_symbol: builtin.string "int_lanes", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(uint8)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(uint8)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("300"))>)]> | Constant(IntLiteral("300"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("300"))>)]>)> !0;
        r1_v1 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !1;
        r2_v2 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("-1"))>)]> | Constant(IntLiteral("-1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("-1"))>)]>)> !2;
        r3_v3 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !3;
        r4_v4 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !4;
        r6_v5 = mojito.literal_materialize (r0_v0) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("300"))>)]>) -> (kgen.simd <Known(1), Known(uint8)>)> !5;
        r7_v6 = mojito.literal_materialize (r2_v2) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("-1"))>)]>) -> (kgen.simd <Known(1), Known(uint8)>)> !6;
        r8_v7 = mojito.literal_materialize (r3_v3) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(uint8)>)> !7;
        r9_v8 = mojito.literal_materialize (r4_v4) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>) -> (kgen.simd <Known(1), Known(uint8)>)> !8;
        r10_v9 = pop.simd_splat (r6_v5) [] []: <(kgen.simd <Known(1), Known(uint8)>) -> (kgen.simd <Known(4), Known(uint8)>)> !9;
        r11_v10 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !10;
        r12_v11 = pop.simd_insertelement (r10_v9, r7_v6, r11_v10) [] []: <(kgen.simd <Known(4), Known(uint8)>, kgen.simd <Known(1), Known(uint8)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(uint8)>)> !11;
        r13_v12 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !12;
        r14_v13 = pop.simd_insertelement (r12_v11, r8_v7, r13_v12) [] []: <(kgen.simd <Known(4), Known(uint8)>, kgen.simd <Known(1), Known(uint8)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(uint8)>)> !13;
        r15_v14 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(3))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !14;
        r5_v15 = pop.simd_insertelement (r14_v13, r9_v8, r15_v14) [] []: <(kgen.simd <Known(4), Known(uint8)>, kgen.simd <Known(1), Known(uint8)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(uint8)>)> !15;
        hlcf.return r5_v15
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier float_lanes, mojito_symbol: builtin.string "float_lanes", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(2), Known(float32)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(2), Known(float32)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1():
        r0_v16 = kgen.param_constant () [] [value: mojito.param <lit.struct <"FloatLiteral" [Val(mojito.param <pop.float_literal  | Constant(PopFloatLiteral("1/10"))>)]> | Constant(FloatLiteral("1/10"))>]: <() -> (lit.struct <"FloatLiteral" [Val(mojito.param <pop.float_literal  | Constant(PopFloatLiteral("1/10"))>)]>)> !16;
        r1_v17 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !17;
        r3_v18 = mojito.literal_materialize (r0_v16) [] []: <(lit.struct <"FloatLiteral" [Val(mojito.param <pop.float_literal  | Constant(PopFloatLiteral("1/10"))>)]>) -> (kgen.simd <Known(1), Known(float32)>)> !18;
        r4_v19 = mojito.literal_materialize (r1_v17) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(float32)>)> !19;
        r5_v20 = pop.simd_splat (r3_v18) [] []: <(kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(2), Known(float32)>)> !20;
        r6_v21 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !21;
        r2_v22 = pop.simd_insertelement (r5_v20, r4_v19, r6_v21) [] []: <(kgen.simd <Known(2), Known(float32)>, kgen.simd <Known(1), Known(float32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(2), Known(float32)>)> !22;
        hlcf.return r2_v22
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier mask_lanes, mojito_symbol: builtin.string "mask_lanes", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(2), Known(bool)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(2), Known(bool)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1():
        r0_v23 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Simd<bool [Bool(true)]>)>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !23;
        r1_v24 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Simd<bool [Bool(false)]>)>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !24;
        r3_v25 = pop.simd_splat (r0_v23) [] []: <(kgen.simd <Known(1), Known(bool)>) -> (kgen.simd <Known(2), Known(bool)>)> !25;
        r4_v26 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !26;
        r2_v27 = pop.simd_insertelement (r3_v25, r1_v24, r4_v26) [] []: <(kgen.simd <Known(2), Known(bool)>, kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(2), Known(bool)>)> !27;
        hlcf.return r2_v27
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier lanes_sum, mojito_symbol: builtin.string "lanes_sum", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(int32)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(int32)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1():
        r0_v28 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !28;
        r1_v29 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !29;
        r2_v30 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !30;
        r3_v31 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]> | Constant(IntLiteral("4"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]>)> !31;
        r7_v32 = mojito.literal_materialize (r0_v28) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int32)>)> !32;
        r8_v33 = mojito.literal_materialize (r1_v29) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int32)>)> !33;
        r9_v34 = mojito.literal_materialize (r2_v30) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>) -> (kgen.simd <Known(1), Known(int32)>)> !34;
        r10_v35 = mojito.literal_materialize (r3_v31) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]>) -> (kgen.simd <Known(1), Known(int32)>)> !35;
        r12_v36 = pop.simd_splat (r7_v32) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)> !36;
        r13_v37 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !37;
        r14_v38 = pop.simd_insertelement (r12_v36, r8_v33, r13_v37) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(int32)>)> !38;
        r15_v39 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !39;
        r16_v40 = pop.simd_insertelement (r14_v38, r9_v34, r15_v39) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(int32)>)> !40;
        r17_v41 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(3))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !41;
        r4_v42 = pop.simd_insertelement (r16_v40, r10_v35, r17_v41) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(int32)>)> !42;
        r5_v43 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !43;
        r11_v44 = mojito.literal_materialize (r5_v43) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(4), Known(int32)>)> !44;
        r6_v45 = pop.add (r4_v42, r11_v44) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(4), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)> !45;
        hlcf.return r6_v45
    }
}

outlined_attributes:
!0 = @[fused[?, fused<mojito.span <73, 76, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?, fused<mojito.span <79, 80, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?, fused<mojito.span <78, 80, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!3 = @[fused[?, fused<mojito.span <82, 83, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!4 = @[fused[?, fused<mojito.span <85, 86, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!5 = @[fused[?, fused<mojito.span <73, 76, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!6 = @[fused[?, fused<mojito.span <78, 80, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!7 = @[fused[?, fused<mojito.span <82, 83, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!8 = @[fused[?, fused<mojito.span <85, 86, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r10]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!15 = @[fused[?, fused<mojito.span <52, 87, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!16 = @[fused[?, fused<mojito.span <168, 171, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!17 = @[fused[?, fused<mojito.span <173, 174, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!18 = @[fused[?, fused<mojito.span <168, 171, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!19 = @[fused[?, fused<mojito.span <173, 174, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!20 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!22 = @[fused[?, fused<mojito.span <145, 175, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!23 = @[fused[?, fused<mojito.span <249, 253, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!24 = @[fused[?, fused<mojito.span <255, 260, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!25 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!26 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!27 = @[fused[?, fused<mojito.span <229, 261, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!28 = @[fused[?, fused<mojito.span <336, 337, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!29 = @[fused[?, fused<mojito.span <339, 340, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!30 = @[fused[?, fused<mojito.span <342, 343, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!31 = @[fused[?, fused<mojito.span <345, 346, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!32 = @[fused[?, fused<mojito.span <336, 337, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!33 = @[fused[?, fused<mojito.span <339, 340, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!34 = @[fused[?, fused<mojito.span <342, 343, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!35 = @[fused[?, fused<mojito.span <345, 346, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!36 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!37 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!38 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!39 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!40 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!41 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!42 = @[fused[?, fused<mojito.span <315, 347, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!43 = @[fused[?, fused<mojito.span <350, 351, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!44 = @[fused[?, fused<mojito.span <350, 351, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!45 = @[fused[?, fused<mojito.span <315, 351, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
