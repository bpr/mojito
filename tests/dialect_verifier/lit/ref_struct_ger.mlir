builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"ref_struct_ger", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Other, mojito_symbol: builtin.string "Other", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"ref_struct_ger", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Box, mojito_symbol: builtin.string "Box", params: builtin.type kgen.generator <[lit.trait <"TrivialRegisterPassable">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Box", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"ref_struct_ger", [], [<"__deinit__", "Box.__deinit__">, <"__moveinit__", "Box.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        lit.struct_field () [] [name: builtin.string "value", type: builtin.type kgen.param <Binder<<"Box", 0, "T"> ["TrivialRegisterPassable"]; ; >>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "other", type: builtin.type lit.struct <"Other" []>]: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier field, mojito_symbol: builtin.string "field", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"box", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"box", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(s0_v0: lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        v1 = lit.ref_struct_ger (s0_v0) [] [field: builtin.string "value"]: <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = lit.ref_load (v1) [] [mojito_place: mojito.place <Some(lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !2;
        r1_v3 = mojito.value_copy (r0_v2) [] []: <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)> !3;
        hlcf.return r1_v3
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier elements, mojito_symbol: builtin.string "elements", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, pop.array <Known(2), lit.struct <"Reg" []>>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain>>, <[<"tuple", PosOrKw, NotVararg, Absent>, <"array", PosOrKw, NotVararg, Absent>, <"reg", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <pop.array <Known(2), lit.struct <"Reg" []>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"tuple", false>, <"array", false>, <"reg", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1(s0_v4: lit.ref <kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v5: lit.ref <pop.array <Known(2), lit.struct <"Reg" []>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s2_v6: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !4:
        r0_v7 = lit.ref_load (s2_v6) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !5;
        v8 = lit.ref_struct_ger (s0_v4) [] [index: builtin.integer <1: i64>]: <(lit.ref <kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Other" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        v90l_v9 = lit.ref_load (v8) [] [mojito_place: mojito.place <Some(kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>), Some(lit.struct <"Other" []>), Absent>]: <(lit.ref <lit.struct <"Other" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Other" []>)> !6;
        v10 = lit.ref_struct_ger (s1_v5) [] [index: builtin.integer <1: i64>]: <(lit.ref <pop.array <Known(2), lit.struct <"Reg" []>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        v91l_v11 = lit.ref_load (v10) [] [mojito_place: mojito.place <Some(pop.array <Known(2), lit.struct <"Reg" []>>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !7;
        hlcf.return r0_v7
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier at_a_parameter, mojito_symbol: builtin.string "at_a_parameter", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"box", PosOrKw, NotVararg, Absent>, <"reg", PosOrKw, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"at_a_parameter", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"box", false>, <"reg", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block7v1(s0_v12: lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v13: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !8:
        r0_v14 = lit.ref_load (s1_v13) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !9;
        v15 = lit.ref_struct_ger (s0_v12) [] [index: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"at_a_parameter", 0, "n">)>]: <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        v92l_v16 = lit.ref_load (v15) [] [mojito_place: mojito.place <Some(lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !10;
        hlcf.return r0_v14
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <967, 976, Absent>>["ref_struct_ger.mojo": line: 39, column: 12]]], []
!2 = @[fused[fused<mojito.span <967, 976, Absent>>["ref_struct_ger.mojo": line: 39, column: 12], fused<mojito.span <967, 976, Some(0)>>["ref_struct_ger.mojo": line: 39, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <967, 976, Absent>>["ref_struct_ger.mojo": line: 39, column: 12], fused<mojito.span <967, 976, Some(0)>>["ref_struct_ger.mojo": line: 39, column: 12]]], [builtin_given_names = builtin.given_names [r1]]
!4 = [builtin_given_names = builtin.given_names [s0, s1, s2]]
!5 = @[fused[fused<mojito.span <1045, 1048, Absent>>["ref_struct_ger.mojo": line: 43, column: 12], fused<mojito.span <1045, 1048, Some(2)>>["ref_struct_ger.mojo": line: 43, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!6 = [builtin_given_names = builtin.given_names [v90l]]
!7 = [builtin_given_names = builtin.given_names [v91l]]
!8 = [builtin_given_names = builtin.given_names [s0, s1]]
!9 = @[fused[fused<mojito.span <1122, 1125, Absent>>["ref_struct_ger.mojo": line: 47, column: 12], fused<mojito.span <1122, 1125, Some(1)>>["ref_struct_ger.mojo": line: 47, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!10 = [builtin_given_names = builtin.given_names [v92l]]
