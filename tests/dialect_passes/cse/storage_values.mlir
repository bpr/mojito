builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier P, mojito_symbol: builtin.string "P", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "x", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type kgen.simd <Known(4), Known(float32)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block3v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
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
    kgen.func () [] [builtin_sym_name: builtin.identifier take, mojito_symbol: builtin.string "take", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)>, <[OwnedInMem], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)>, <[OwnedInMem], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r4_v0: kgen.simd <Known(4), Known(float32)>) !0:
        r5_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r5_v1) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        pop.store (r4_v0, r5_v1) [] []: <(kgen.simd <Known(4), Known(float32)>, kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        pop.stack_alloc_lifetime_end (r5_v1) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        r0_v2 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("99"))>)]> | Constant(IntLiteral("99"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("99"))>)]>)> !2;
        r1_v3 = mojito.literal_materialize (r0_v2) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("99"))>)]>) -> (kgen.simd <Known(1), Known(float32)>)> !3;
        r2_v4 = pop.simd_splat (r1_v3) [] []: <(kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)> !4;
        pop.stack_alloc_lifetime_start (r5_v1) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        pop.store (r2_v4, r5_v1) [] []: <(kgen.simd <Known(4), Known(float32)>, kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        r3_v5 = pop.load (r5_v1) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> (kgen.simd <Known(4), Known(float32)>)> !5;
        pop.stack_alloc_lifetime_end (r5_v1) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        hlcf.return r3_v5
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier splats, mojito_symbol: builtin.string "splats", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(r8_v6: kgen.simd <Known(1), Known(float32)>) !6:
        r9_v7 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(float32)>, Known(0)>)> !7;
        pop.stack_alloc_lifetime_start (r9_v7) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(float32)>, Known(0)>) -> ()>;
        pop.store (r8_v6, r9_v7) [] []: <(kgen.simd <Known(1), Known(float32)>, kgen.pointer <kgen.simd <Known(1), Known(float32)>, Known(0)>) -> ()>;
        r10_v8 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>)> !8;
        r11_v9 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>)> !9;
        r0_v10 = pop.load (r9_v7) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(float32)>, Known(0)>) -> (kgen.simd <Known(1), Known(float32)>)> !10;
        r1_v11 = pop.simd_splat (r0_v10) [] []: <(kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)> !11;
        r2_v12 = kgen.call (r1_v11) [] [callee: kgen.func_symbol <"take", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)>, <[OwnedInMem], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)> !12;
        pop.stack_alloc_lifetime_start (r10_v8) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        pop.store (r2_v12, r10_v8) [] []: <(kgen.simd <Known(4), Known(float32)>, kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        r4_v13 = pop.simd_splat (r0_v10) [] []: <(kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)> !13;
        pop.stack_alloc_lifetime_start (r11_v9) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        pop.store (r4_v13, r11_v9) [] []: <(kgen.simd <Known(4), Known(float32)>, kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        r5_v14 = pop.load (r10_v8) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> (kgen.simd <Known(4), Known(float32)>)> !14;
        pop.stack_alloc_lifetime_end (r10_v8) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        r6_v15 = pop.load (r11_v9) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> (kgen.simd <Known(4), Known(float32)>)> !15;
        pop.stack_alloc_lifetime_end (r11_v9) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> ()>;
        r7_v16 = pop.add (r5_v14, r6_v15) [] []: <(kgen.simd <Known(4), Known(float32)>, kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)> !16;
        hlcf.return r7_v16
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier fields, mojito_symbol: builtin.string "fields", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"P" []>) -> (kgen.simd <Known(4), Known(float32)>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"P" []>) -> (kgen.simd <Known(4), Known(float32)>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"p", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block12v1(r3_v17: lit.struct <"P" []>) !17:
        r4_v18 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"P" []>, Known(0)>)> !18;
        pop.stack_alloc_lifetime_start (r4_v18) [] []: <(kgen.pointer <lit.struct <"P" []>, Known(0)>) -> ()>;
        pop.store (r3_v17, r4_v18) [] []: <(lit.struct <"P" []>, kgen.pointer <lit.struct <"P" []>, Known(0)>) -> ()>;
        r5_v19 = kgen.struct_gep (r4_v18) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"P" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>)> !19;
        r0_v20 = pop.load (r5_v19) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> (kgen.simd <Known(4), Known(float32)>)> !20;
        r6_v21 = kgen.struct_gep (r4_v18) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"P" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>)> !21;
        r1_v22 = pop.load (r6_v21) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> (kgen.simd <Known(4), Known(float32)>)> !22;
        r2_v23 = pop.add (r0_v20, r1_v22) [] []: <(kgen.simd <Known(4), Known(float32)>, kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)> !23;
        hlcf.return r2_v23
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r4]]
!1 = @[name: "v", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r5]]
!2 = @[fused[?, fused<mojito.span <180, 182, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, fused<mojito.span <180, 182, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, fused<mojito.span <180, 182, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!5 = @[fused[?, fused<mojito.span <194, 195, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!6 = @[fused[?]], [builtin_given_names = builtin.given_names [r8]]
!7 = @[name: "a", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r9]]
!8 = @[name: "u", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r10]]
!9 = @[name: "w", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r11]]
!10 = @[fused[?, fused<mojito.span <288, 289, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!11 = @[fused[?, fused<mojito.span <265, 290, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!12 = @[fused[?, fused<mojito.span <260, 291, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!13 = @[fused[?, fused<mojito.span <304, 329, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!14 = @[fused[?, fused<mojito.span <341, 342, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!15 = @[fused[?, fused<mojito.span <345, 346, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!16 = @[fused[?, fused<mojito.span <341, 346, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!17 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!18 = @[name: "p", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r4]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!20 = @[fused[?, fused<mojito.span <404, 407, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!22 = @[fused[?, fused<mojito.span <410, 413, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!23 = @[fused[?, fused<mojito.span <404, 413, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
