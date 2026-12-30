builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier int_splat, mojito_symbol: builtin.string "int_splat", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(uint8)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(uint8)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("300"))>)]> | Constant(IntLiteral("300"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("300"))>)]>)> !0;
        r1_v1 = mojito.literal_materialize (r0_v0) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("300"))>)]>) -> (kgen.simd <Known(4), Known(uint8)>)> !1;
        hlcf.return r1_v1
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier float_splat, mojito_symbol: builtin.string "float_splat", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(float32)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(float32)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1():
        r0_v2 = kgen.param_constant () [] [value: mojito.param <lit.struct <"FloatLiteral" [Val(mojito.param <pop.float_literal  | Constant(PopFloatLiteral("1/10"))>)]> | Constant(FloatLiteral("1/10"))>]: <() -> (lit.struct <"FloatLiteral" [Val(mojito.param <pop.float_literal  | Constant(PopFloatLiteral("1/10"))>)]>)> !2;
        r1_v3 = mojito.literal_materialize (r0_v2) [] []: <(lit.struct <"FloatLiteral" [Val(mojito.param <pop.float_literal  | Constant(PopFloatLiteral("1/10"))>)]>) -> (kgen.simd <Known(4), Known(float32)>)> !3;
        hlcf.return r1_v3
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier splat_sum, mojito_symbol: builtin.string "splat_sum", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(int32)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(int32)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1():
        r0_v4 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !4;
        r4_v5 = mojito.literal_materialize (r0_v4) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int32)>)> !5;
        r1_v6 = pop.simd_splat (r4_v5) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)> !6;
        r2_v7 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !7;
        r5_v8 = mojito.literal_materialize (r2_v7) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(4), Known(int32)>)> !8;
        r3_v9 = pop.add (r1_v6, r5_v8) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(4), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)> !9;
        hlcf.return r3_v9
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier scalar_splat, mojito_symbol: builtin.string "scalar_splat", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(int32)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(int32)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1():
        r0_v10 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("7"))>)]> | Constant(IntLiteral("7"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("7"))>)]>)> !10;
        r1_v11 = mojito.literal_materialize (r0_v10) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("7"))>)]>) -> (kgen.simd <Known(1), Known(int32)>)> !11;
        r2_v12 = pop.simd_splat (r1_v11) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)> !12;
        hlcf.return r2_v12
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier mask_fill, mojito_symbol: builtin.string "mask_fill", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(bool)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(4), Known(bool)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1():
        r0_v13 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Simd<bool [Bool(true)]>)>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !13;
        r1_v14 = pop.simd_splat (r0_v13) [] []: <(kgen.simd <Known(1), Known(bool)>) -> (kgen.simd <Known(4), Known(bool)>)> !14;
        hlcf.return r1_v14
    }
}

outlined_attributes:
!0 = @[fused[?, fused<mojito.span <73, 76, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?, fused<mojito.span <52, 77, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?, fused<mojito.span <158, 161, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, fused<mojito.span <135, 162, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, fused<mojito.span <237, 238, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[?, fused<mojito.span <237, 238, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!6 = @[fused[?, fused<mojito.span <216, 239, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!7 = @[fused[?, fused<mojito.span <242, 243, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!8 = @[fused[?, fused<mojito.span <242, 243, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!9 = @[fused[?, fused<mojito.span <216, 243, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!10 = @[fused[?, fused<mojito.span <327, 328, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!11 = @[fused[?, fused<mojito.span <321, 329, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!12 = @[fused[?, fused<mojito.span <300, 330, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!13 = @[fused[?, fused<mojito.span <408, 412, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!14 = @[fused[?, fused<mojito.span <383, 413, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
