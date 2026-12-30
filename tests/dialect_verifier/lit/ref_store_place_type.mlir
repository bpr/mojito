builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"access", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Other, mojito_symbol: builtin.string "Other", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"access", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Box, mojito_symbol: builtin.string "Box", params: builtin.type kgen.generator <[lit.trait <"TrivialRegisterPassable">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Box", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"access", [], [<"__deinit__", "Box.__deinit__">, <"__moveinit__", "Box.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        lit.struct_field () [] [name: builtin.string "value", type: builtin.type kgen.param <Binder<<"Box", 0, "T"> ["TrivialRegisterPassable"]; ; >>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "other", type: builtin.type lit.struct <"Other" []>]: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier writes, mojito_symbol: builtin.string "writes", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"box", PosOrKw, NotVararg, Absent>, <"reg", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"box", false>, <"reg", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(s0_v0: lit.ref <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v2 = lit.ref_load (s1_v1) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !1;
        v3 = lit.ref_struct_ger (s0_v0) [] [field: builtin.string "value"]: <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !2;
        lit.ref_store (r0_v2, v3) [] [mojito_place: mojito.place <Some(lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>), Some(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Absent>]: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>, lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !3;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1]]
!1 = @[fused[fused<mojito.span <1113, 1116, Absent>>["access.mojo": line: 53, column: 17], fused<mojito.span <1113, 1116, Some(1)>>["access.mojo": line: 53, column: 17]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <1101, 1116, Absent>>["access.mojo": line: 53, column: 5]]], []
!3 = @[fused[fused<mojito.span <1101, 1116, Absent>>["access.mojo": line: 53, column: 5]]], []
