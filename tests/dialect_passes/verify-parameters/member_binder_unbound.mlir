builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Shape, mojito_symbol: builtin.string "Shape", params: builtin.type kgen.generator <[lit.trait <"Shape">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Shape", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_at_ov_Box_k_Int, mojito_symbol: builtin.string "__trait_dispatch.at$ov$Box$k$Int", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"Box" [Val(<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Shape.at", 0, "k">)>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[<"k", PosOrKw, NotVararg, Absent>] {}>, [Value<"Shape.at", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>, lit.struct <"Box" [Val(<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Shape.at", 0, "k">)>)]>) -> (kgen.none )>, sourceName: builtin.string "at", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block3v1(v0: kgen.param <SelfType>, v1: lit.struct <"Box" [Val(<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Shape.at", 0, "k">)>)]>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Box, mojito_symbol: builtin.string "Box", params: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.none , <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"Box", 0>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"declared_member_binders", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Row, mojito_symbol: builtin.string "Row", params: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.none , <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"Row", 0>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"declared_member_binders", [], [<"__deinit__", "Row.__deinit__">, <"__moveinit__", "Row.__moveinit__">], [], false, [], [], [<"At", [Value(<"Row.At", 0, "k">)], lit.struct <"Box" [Val(<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Row.At", 0, "k">)>)]>>], [<"At", kgen.generator <[lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.none , <[<"k", PosOrKw, NotVararg, Absent>] {}>, [Value<"Row.At", 0>]>, <kgen.type  | TypeShape(lit.struct <"Box" [Val(<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Row.At", 0, "k">)>)]>)>>]>]: <() -> ()>
    {
      ^block5v1():
        lit.struct_field () [] [name: builtin.string "next", type: builtin.type lit.struct <"Box" [Val(<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Row", 0, "n">)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Row", 0, "Next"> : kgen.type >, value: builtin.type lit.struct <"Box" [Val(<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Row.At", 0, "k">)>)]>]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier DType, mojito_symbol: builtin.string "DType", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.dtype", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block6v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.dtype ]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block7v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)>]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMDLength, mojito_symbol: builtin.string "SIMDLength", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.simd_length", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block8v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type mojito.index ]: <() -> ()>
    }
}