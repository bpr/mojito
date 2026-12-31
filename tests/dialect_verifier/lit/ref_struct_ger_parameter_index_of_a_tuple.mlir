builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"ref_struct_ger", [[Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Other, mojito_symbol: builtin.string "Other", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"ref_struct_ger", [[Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block3v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier at_a_parameter, mojito_symbol: builtin.string "at_a_parameter", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"box", PosOrKw, NotVararg, Absent>, <"reg", PosOrKw, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"at_a_parameter", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"box", false>, <"reg", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(s0_v0: lit.ref <kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v2 = lit.ref_load (s1_v1) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !1;
        v3 = lit.ref_struct_ger (s0_v0) [] [index: kgen.param_decl_ref <"at_a_parameter", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <(lit.ref <kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v92l_v4 = lit.ref_load (v3) [] [mojito_place: mojito.place <Some(kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !2;
        hlcf.return r0_v2
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1]]
!1 = @[fused[fused<mojito.span <1122, 1125, Absent>>["ref_struct_ger.mojo": line: 47, column: 12], fused<mojito.span <1122, 1125, Some(1)>>["ref_struct_ger.mojo": line: 47, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!2 = [builtin_given_names = builtin.given_names [v92l]]
