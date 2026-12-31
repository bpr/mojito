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
    kgen.func () [] [builtin_sym_name: builtin.identifier loop_carried, mojito_symbol: builtin.string "loop_carried", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r18_v0: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) !0:
        r19_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r19_v1) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        pop.store (r18_v0, r19_v1) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        r20_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !2;
        r0_v3 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !3;
        r11_v4 = mojito.literal_materialize (r0_v3) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        r1_v5 = kgen.struct_create (r11_v4) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !5;
        pop.stack_alloc_lifetime_start (r20_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        pop.store (r1_v5, r20_v2) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block11v1():
            r2_v7 = pop.load (r20_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !6;
            r3_v8 = pop.load (r19_v1) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !7;
            r13_v9 = mojito.field_get (r2_v7) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !8;
            r14_v10 = mojito.field_get (r3_v8) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !9;
            r4_v11 = pop.cmp (r13_v9, r14_v10) [] [pred: kgen.cmp_pred <Lt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !10;
            hlcf.if (r4_v11) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block12v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block13v1():
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            };
            r5_v12 = pop.load (r20_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !11;
            pop.stack_alloc_lifetime_end (r20_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
            r6_v13 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !12;
            r12_v14 = mojito.literal_materialize (r6_v13) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !13;
            r7_v15 = kgen.struct_create (r12_v14) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !14;
            r15_v16 = mojito.field_get (r5_v12) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !15;
            r16_v17 = mojito.field_get (r7_v15) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !16;
            r17_v18 = pop.add (r15_v16, r16_v17) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !17;
            r8_v19 = kgen.struct_create (r17_v18) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !18;
            pop.stack_alloc_lifetime_start (r20_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
            pop.store (r8_v19, r20_v2) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        };
        r10_v6 = pop.load (r20_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !19;
        pop.stack_alloc_lifetime_end (r20_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        hlcf.return r10_v6
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r18]]
!1 = @[name: "n", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r19]]
!2 = @[name: "i", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r20]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r10]]
