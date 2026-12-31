builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Shape, mojito_symbol: builtin.string "Shape", params: builtin.type kgen.generator <[lit.trait <"Shape">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Shape", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_at_ov_Box_k_Int, mojito_symbol: builtin.string "__trait_dispatch.at$ov$Box$k$Int", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"Box" [Val(kgen.param_decl_ref <"Shape.at", 0, "k"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[<"k", PosOrKw, NotVararg, Absent>] {}>, [Value<"Shape.at", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"Box" [Val(kgen.param_decl_ref <"Shape.at", 0, "k"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "at", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block3v1(v0: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v1: lit.ref <lit.struct <"Box" [Val(kgen.param_decl_ref <"Shape.at", 0, "k"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Box, mojito_symbol: builtin.string "Box", params: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.none , <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"Box", 0>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"trait_requirement_struct", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block4v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Crate, mojito_symbol: builtin.string "Crate", params: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.none , <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"Crate", 0>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"trait_requirement_struct", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block5v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier DType, mojito_symbol: builtin.string "DType", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.dtype", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block6v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.dtype ]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block7v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMDLength, mojito_symbol: builtin.string "SIMDLength", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.simd_length", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block8v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type mojito.index ]: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block9v1():
        hlcf.return 
    }
}