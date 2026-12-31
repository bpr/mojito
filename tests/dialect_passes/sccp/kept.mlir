builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block3v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block4v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block5v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block6v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block7v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block8v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier kept, mojito_symbol: builtin.string "kept", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(kgen.simd <Known(1), Known(uint)>) -> (kgen.simd <Known(1), Known(uint)>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"u", PosOrKw, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"kept", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.simd <Known(1), Known(uint)>) -> (kgen.simd <Known(1), Known(uint)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r21_v0: kgen.simd <Known(1), Known(uint)>) !0:
        r22_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(uint)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r22_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(uint)>, Known(0)>) -> ()>;
        pop.store (r21_v0, r22_v1) [] []: <(kgen.simd <Known(1), Known(uint)>, kgen.pointer <kgen.simd <Known(1), Known(uint)>, Known(0)>) -> ()>;
        r23_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !2;
        r24_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(uint)>, Known(0)>)> !3;
        r25_v4 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !4;
        r26_v5 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !5;
        r1_v6 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !6;
        r2_v7 = mojito.literal_materialize (r1_v6) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !7;
        r0_v8 = pop.load (r25_v4) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
        pop.stack_alloc_lifetime_end (r25_v4) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r3_v9 = pop.mul (r0_v8, r2_v7) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        pop.stack_alloc_lifetime_start (r26_v5) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r3_v9, r26_v5) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.stack_alloc_lifetime_end (r26_v5) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r5_v10 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !10;
        r6_v11 = mojito.literal_materialize (r5_v10) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !11;
        r20_v12 = kgen.param_constant () [] [value: kgen.param_expr <mul, [mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(2))>, kgen.param_decl_ref <"kept", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !12;
        r4_v13 = mojito.field_get (r20_v12) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !13;
        r7_v14 = pop.add (r4_v13, r6_v11) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !14;
        pop.stack_alloc_lifetime_start (r23_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r7_v14, r23_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r8_v15 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !15;
        r9_v16 = mojito.literal_materialize (r8_v15) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>) -> (kgen.simd <Known(1), Known(uint)>)> !16;
        pop.stack_alloc_lifetime_start (r24_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(uint)>, Known(0)>) -> ()>;
        pop.store (r9_v16, r24_v3) [] []: <(kgen.simd <Known(1), Known(uint)>, kgen.pointer <kgen.simd <Known(1), Known(uint)>, Known(0)>) -> ()>;
        r10_v17 = pop.load (r23_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !17;
        pop.stack_alloc_lifetime_end (r23_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r11_v18 = kgen.call (r10_v17) [] [callee: kgen.func_symbol <"print", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )> !18;
        r12_v19 = pop.load (r22_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(uint)>, Known(0)>) -> (kgen.simd <Known(1), Known(uint)>)> !19;
        r13_v20 = pop.load (r24_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(uint)>, Known(0)>) -> (kgen.simd <Known(1), Known(uint)>)> !20;
        pop.stack_alloc_lifetime_end (r24_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(uint)>, Known(0)>) -> ()>;
        r15_v21 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !21;
        r16_v22 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !22;
        r17_v23 = pop.floordiv (r15_v21, r16_v22) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !23;
        r18_v24 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(64))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !24;
        r19_v25 = pop.shl (r15_v21, r18_v24) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !25;
        r14_v26 = pop.add (r12_v19, r13_v20) [] []: <(kgen.simd <Known(1), Known(uint)>, kgen.simd <Known(1), Known(uint)>) -> (kgen.simd <Known(1), Known(uint)>)> !26;
        hlcf.return r14_v26
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print, mojito_symbol: builtin.string "print", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r21]]
!1 = @[name: "u", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r22]]
!2 = @[name: "a", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r23]]
!3 = @[name: "b", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r24]]
!4 = @[name: "n", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r25]]
!5 = @[name: "m", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r26]]
!6 = @[fused[?, fused<mojito.span <134, 135, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!7 = @[fused[?, fused<mojito.span <134, 135, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!8 = @[fused[?, fused<mojito.span <130, 131, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!9 = @[fused[?, fused<mojito.span <130, 135, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!10 = @[fused[?, fused<mojito.span <152, 153, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!11 = @[fused[?, fused<mojito.span <152, 153, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r20]]
!13 = @[fused[?, fused<mojito.span <148, 149, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!14 = @[fused[?, fused<mojito.span <148, 153, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!15 = @[fused[?, fused<mojito.span <172, 173, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!16 = @[fused[?, fused<mojito.span <172, 173, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!17 = @[fused[?, fused<mojito.span <184, 185, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!18 = @[fused[?, fused<mojito.span <174, 186, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!19 = @[fused[?, fused<mojito.span <198, 199, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!20 = @[fused[?, fused<mojito.span <202, 203, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!23 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!24 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!25 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r19]]
!26 = @[fused[?, fused<mojito.span <198, 203, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
