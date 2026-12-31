builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier S, mojito_symbol: builtin.string "S", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"AnyType">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "a", type: builtin.type lit.struct <"T" []>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "b", type: builtin.type lit.struct <"T" []>]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier T, mojito_symbol: builtin.string "T", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"AnyType">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block3v1():
        lit.struct_field () [] [name: builtin.string "c", type: builtin.type lit.struct <"U" []>]: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier __toplevel__, mojito_symbol: builtin.string "__toplevel__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"S" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_slots: mojito.slots <[<"x", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(s0_v0: lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"y", false>]: <() -> (lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !2;
        r9_v3 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !3;
        v4 = lit.ref_struct_ger (s0_v0) [] [field: builtin.string "a"]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"T" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        r2_v5 = lit.ref_load (v4) [] [mojito_place: mojito.place <Some(lit.struct <"S" []>), Some(lit.struct <"T" []>), Absent>]: <(lit.ref <lit.struct <"T" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"T" []>)> !4;
        r1_v6 = lit.load_consume (s0_v0) [] [mojito_var_use: mojito.var_use <Move, Absent>]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"S" []>)> !5;
        hlcf.if (r9_v3) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block5v1():
            lit.ref_store (r1_v6, s1_v1) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"S" []>), false>]: <(lit.struct <"S" []>, lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block6v1():
            hlcf.yield () [] []: <() -> ()>
        };
        v7 = lit.ref_struct_ger (s1_v1) [] [field: builtin.string "a"]: <(lit.ref <lit.struct <"S" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"T" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        lit.ref_store (r2_v5, v7) [] [mojito_place: mojito.place <Some(lit.struct <"S" []>), Some(lit.struct <"T" []>), Absent>]: <(lit.struct <"T" []>, lit.ref <lit.struct <"T" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.return r0_v2
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = [builtin_given_names = builtin.given_names [r0]]
!3 = [builtin_given_names = builtin.given_names [r9]]
!4 = [builtin_given_names = builtin.given_names [r2]]
!5 = [builtin_given_names = builtin.given_names [r1]]
