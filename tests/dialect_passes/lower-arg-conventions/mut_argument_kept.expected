builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], [], []>]: <() -> ()>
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
    kgen.func () [] [builtin_sym_name: builtin.identifier bump, mojito_symbol: builtin.string "bump", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.none )>, <[Mut], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.simd <Known(1), Known(int)>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Mut], <false, false>, <1, Default>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r7_v0: kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) !0:
        r1_v1 = mojito.pointer_convert (r7_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = pop.load (r1_v1) [] []: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        r2_v3 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !3;
        r3_v4 = mojito.literal_materialize (r2_v3) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        r4_v5 = pop.add (r0_v2, r3_v4) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r6_v6 = mojito.pointer_convert (r7_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !6;
        pop.store (r4_v5, r6_v6) [] []: <(kgen.simd <Known(1), Known(int)>, lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r7]]
!1 = @[fused[?, fused<mojito.span <287, 288, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?, fused<mojito.span <287, 288, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, fused<mojito.span <292, 293, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, fused<mojito.span <292, 293, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!5 = @[fused[?, fused<mojito.span <287, 288, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!6 = @[fused[?, fused<mojito.span <287, 288, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
