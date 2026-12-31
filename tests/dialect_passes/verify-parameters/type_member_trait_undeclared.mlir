builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Keyed, mojito_symbol: builtin.string "Keyed", params: builtin.type kgen.generator <[lit.trait <"Keyed">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Keyed", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Buf, mojito_symbol: builtin.string "Buf", params: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.none , <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"Buf", 0>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"type_member", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block3v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block4v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block5v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block6v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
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
    kgen.generator () [] [builtin_sym_name: builtin.identifier take, mojito_symbol: builtin.string "take", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Keyed">], kgen.func <builtin.function <(lit.ref <lit.struct <"Buf" [Val(kgen.get_witness <kgen.type <kgen.param <Binder<<"take", 0, "T"> ["Keyed"]; ; >>> : kgen.type , "Absent", "K"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"take", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Buf" [Val(kgen.get_witness <kgen.type <kgen.param <Binder<<"take", 0, "T"> ["Keyed"]; ; >>> : kgen.type , "Absent", "K"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>, mojito_body: mojito.body <Absent, [], [], [], []>]: <() -> ()>
    {
      ^block10v1(r0_v0: kgen.pointer <lit.struct <"Buf" [Val(kgen.get_witness <kgen.type <kgen.param <Binder<<"take", 0, "T"> ["Keyed"]; ; >>> : kgen.type , "Absent", "K"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) !0:
        hlcf.return 
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier DType, mojito_symbol: builtin.string "DType", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.dtype", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block11v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.dtype ]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block12v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMDLength, mojito_symbol: builtin.string "SIMDLength", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.simd_length", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block13v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type mojito.index ]: <() -> ()>
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0]]
