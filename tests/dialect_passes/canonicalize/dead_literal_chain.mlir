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
    kgen.generator () [] [builtin_sym_name: builtin.identifier literal_statement, mojito_symbol: builtin.string "literal_statement", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"ImplicitlyCopyable", "Deinitable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"literal_statement", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Binder<<"literal_statement", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"literal_statement", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"literal_statement", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>) -> (kgen.param <Binder<<"literal_statement", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r4_v0: kgen.pointer <kgen.param <Binder<<"literal_statement", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>) !0:
        r0_v1 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("42"))>)]> | Constant(IntLiteral("42"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("42"))>)]>)> !1;
        r3_v2 = mojito.literal_materialize (r0_v1) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("42"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        r2_v3 = kgen.struct_create (r3_v2) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !3;
        r5_v4 = mojito.pointer_convert (r4_v0) [] []: <(kgen.pointer <kgen.param <Binder<<"literal_statement", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"literal_statement", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !4;
        r6_v5 = pop.load (r5_v4) [] []: <(lit.ref <kgen.param <Binder<<"literal_statement", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Binder<<"literal_statement", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)> !5;
        r1_v6 = mojito.value_copy (r6_v5) [] []: <(kgen.param <Binder<<"literal_statement", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>) -> (kgen.param <Binder<<"literal_statement", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)> !6;
        hlcf.return r1_v6
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r4]]
!1 = @[fused[?, fused<mojito.span <210, 212, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!6 = @[fused[?, fused<mojito.span <224, 225, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
