builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bag, mojito_symbol: builtin.string "Bag", params: builtin.type kgen.generator <[lit.trait <"AnyType">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["AnyType"])>), Val(kgen.param_decl_ref <"Bag", 0, "Ts"> : kgen.param_list <lit.trait <"AnyType">>)]>], kgen.none , <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Type<"Bag", 0, Absent, Absent>, Value<"Bag", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"pack_element", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier DType, mojito_symbol: builtin.string "DType", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.dtype", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block3v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.dtype ]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block4v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMDLength, mojito_symbol: builtin.string "SIMDLength", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.simd_length", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block5v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type mojito.index ]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier TypeList, mojito_symbol: builtin.string "TypeList", params: builtin.type kgen.generator <[lit.meta <lit.trait <"AnyType">>, kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>], kgen.none , <[<"Trait", Inferred, NotVararg, Absent>, <"values", PosOrKw, NotVararg, Absent>] {}>, [Value<"TypeList", 0>, Value<"TypeList", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.variadics", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block6v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Bag_first, mojito_symbol: builtin.string "Bag.first", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"Bag", 0, "Ts"> : kgen.param_list <lit.trait <"AnyType">>, kgen.param_decl_ref <"Bag.first", 0, "i"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : lit.trait <"AnyType">)>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"i", PosOrKw, NotVararg, Absent>] {}>, [Value<"Bag.first", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bag" [Ty(kgen.param <Binder<<"Bag", 0, "*Ts"> ["AnyType"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"Bag", 0, "Ts"> : kgen.param_list <lit.trait <"AnyType">>, kgen.param_decl_ref <"Bag.first", 0, "i"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : lit.trait <"AnyType">)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>, <"x", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block7v1(s0_v0: lit.ref <lit.struct <"Bag" [Ty(kgen.param <Binder<<"Bag", 0, "*Ts"> ["AnyType"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"Bag", 0, "Ts"> : kgen.param_list <lit.trait <"AnyType">>, kgen.param_decl_ref <"Bag.first", 0, "i"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : lit.trait <"AnyType">)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1]]
