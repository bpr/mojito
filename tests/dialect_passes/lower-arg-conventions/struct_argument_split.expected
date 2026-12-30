builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Q, mojito_symbol: builtin.string "Q", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Copyable", "Movable", "TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "a", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "b", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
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
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], [], []>]: <() -> ()>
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
    kgen.func () [] [builtin_sym_name: builtin.identifier struct_argument_split, mojito_symbol: builtin.string "struct_argument_split", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Q" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Q" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"q", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block18v1(r6_v0: lit.struct <"Q" []>) !0:
        r7_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Q" []>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r7_v1) [] []: <(kgen.pointer <lit.struct <"Q" []>, Known(0)>) -> ()>;
        pop.store (r6_v0, r7_v1) [] []: <(lit.struct <"Q" []>, kgen.pointer <lit.struct <"Q" []>, Known(0)>) -> ()>;
        r1_v2 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("10"))>)]> | Constant(IntLiteral("10"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("10"))>)]>)> !2;
        r2_v3 = mojito.literal_materialize (r1_v2) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("10"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !3;
        r8_v4 = kgen.struct_gep (r7_v1) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Q" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !4;
        r0_v5 = pop.load (r8_v4) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r3_v6 = pop.mul (r0_v5, r2_v3) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !6;
        r9_v7 = kgen.struct_gep (r7_v1) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"Q" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !7;
        r4_v8 = pop.load (r9_v7) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
        r5_v9 = pop.add (r3_v6, r4_v8) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        hlcf.return r5_v9
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r6]]
!1 = @[name: "q", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r7]]
!2 = @[fused[?, fused<mojito.span <221, 223, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, fused<mojito.span <221, 223, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!5 = @[fused[?, fused<mojito.span <215, 218, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!6 = @[fused[?, fused<mojito.span <215, 223, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!8 = @[fused[?, fused<mojito.span <226, 229, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!9 = @[fused[?, fused<mojito.span <215, 229, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
