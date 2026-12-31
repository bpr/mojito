builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier S, mojito_symbol: builtin.string "S", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [<"__deinit__", "S.__deinit__">, <"__moveinit__", "S.__moveinit__">], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "n", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "t", type: builtin.type lit.struct <"__module$std$string$String" []>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block3v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block7v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block8v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block10v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block11v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block12v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block13v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block14v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block15v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block16v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block17v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier compute, mojito_symbol: builtin.string "compute", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block18v1():
        r20_v0 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"S" []>, Known(0)>)> !0;
        r21_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>)> !1;
        r0_v2 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !2;
        r15_v3 = mojito.literal_materialize (r0_v2) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !3;
        r1_v4 = kgen.struct_create (r15_v3) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !4;
        r2_v5 = kgen.param_constant () [] [value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("a"))>)]> | Constant(Str("a"))>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("a"))>)]>)> !5;
        r25_v6 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>)> !6;
        pop.stack_alloc_lifetime_start (r25_v6) [] []: <(kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>) -> ()>;
        r26_v7 = kgen.call (r2_v5, r25_v6) [] [callee: kgen.func_symbol <"__module$std$string$String.__init__$ov$StringLiteral", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("a"))>)]>, lit.struct <"__module$std$string$String" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"data", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("a"))>)]>, kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>) -> (kgen.none )> !7;
        r3_v8 = pop.load (r25_v6) [] []: <(kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>) -> (lit.struct <"__module$std$string$String" []>)> !8;
        pop.stack_alloc_lifetime_end (r25_v6) [] []: <(kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>) -> ()>;
        pop.stack_alloc_lifetime_start (r21_v1) [] []: <(kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>) -> ()>;
        pop.store (r3_v8, r21_v1) [] []: <(lit.struct <"__module$std$string$String" []>, kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>) -> ()>;
        r4_v9 = pop.load (r21_v1) [] []: <(kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>) -> (lit.struct <"__module$std$string$String" []>)> !9;
        pop.stack_alloc_lifetime_end (r21_v1) [] []: <(kgen.pointer <lit.struct <"__module$std$string$String" []>, Known(0)>) -> ()>;
        r5_v10 = kgen.struct_create (r1_v4, r4_v9) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"__module$std$string$String" []>) -> (lit.struct <"S" []>)> !10;
        pop.stack_alloc_lifetime_start (r20_v0) [] []: <(kgen.pointer <lit.struct <"S" []>, Known(0)>) -> ()>;
        pop.store (r5_v10, r20_v0) [] []: <(lit.struct <"S" []>, kgen.pointer <lit.struct <"S" []>, Known(0)>) -> ()>;
        r22_v11 = kgen.struct_gep (r20_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"S" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !11;
        r6_v12 = pop.load (r22_v11) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !12;
        r7_v13 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !13;
        r16_v14 = mojito.literal_materialize (r7_v13) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !14;
        r8_v15 = kgen.struct_create (r16_v14) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !15;
        r17_v16 = mojito.field_get (r6_v12) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !16;
        r18_v17 = mojito.field_get (r8_v15) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !17;
        r19_v18 = pop.add (r17_v16, r18_v17) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !18;
        r9_v19 = kgen.struct_create (r19_v18) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !19;
        r23_v20 = kgen.struct_gep (r20_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"S" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !20;
        pop.store (r9_v19, r23_v20) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        r24_v21 = kgen.struct_gep (r20_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"S" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !21;
        r11_v22 = pop.load (r24_v21) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !22;
        r13_v23 = mojito.pointer_convert (r20_v0) [] []: <(kgen.pointer <lit.struct <"S" []>, Known(0)>) -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !23;
        r14_v24 = mojito.call_method (r13_v23) [] [mojito_method_call: mojito.method_call <"__deinit__", Some("S.__deinit__"), false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !24;
        pop.stack_alloc_lifetime_end (r20_v0) [] []: <(kgen.pointer <lit.struct <"S" []>, Known(0)>) -> ()>;
        hlcf.return r11_v22
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier S___deinit__, mojito_symbol: builtin.string "S.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <true, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier __module_std_string_String___init___ov_StringLiteral, mojito_symbol: builtin.string "__module$std$string$String.__init__$ov$StringLiteral", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("a"))>)]>, lit.struct <"__module$std$string$String" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"data", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("a"))>)]>, lit.struct <"__module$std$string$String" []>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[name: "s", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r20]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r21]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r25]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r26]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r22]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r19]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!20 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r23]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r24]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!23 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!24 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
