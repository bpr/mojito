builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier DType, mojito_symbol: builtin.string "DType", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Equatable", "Hashable", "ImplicitlyCopyable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.dtype", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.dtype ]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 0, "_mlir_type"> : kgen.type >, value: builtin.type kgen.dtype ]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 1, "_uint1"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(_uint1))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(_uint1))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 2, "_uint2"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(_uint2))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(_uint2))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 3, "_uint4"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(_uint4))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(_uint4))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 4, "bfloat16"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(bfloat16))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(bfloat16))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 5, "bool"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(bool))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(bool))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 6, "float16"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float16))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float16))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 7, "float32"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float32))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float32))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 8, "float4_e2m1fn"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float4_e2m1fn))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float4_e2m1fn))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 9, "float64"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float64))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float64))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 10, "float6_e2m3fn"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float6_e2m3fn))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float6_e2m3fn))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 11, "float6_e3m2fn"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float6_e3m2fn))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float6_e3m2fn))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 12, "float8_e3m4"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e3m4))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float8_e3m4))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 13, "float8_e4m3fn"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e4m3fn))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float8_e4m3fn))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 14, "float8_e4m3fnuz"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e4m3fnuz))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float8_e4m3fnuz))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 15, "float8_e5m2"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e5m2))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float8_e5m2))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 16, "float8_e5m2fnuz"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e5m2fnuz))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float8_e5m2fnuz))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 17, "float8_e8m0fnu"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e8m0fnu))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(float8_e8m0fnu))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 18, "int"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(int))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 19, "int128"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int128))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(int128))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 20, "int16"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int16))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(int16))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 21, "int256"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int256))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(int256))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 22, "int32"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int32))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(int32))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 23, "int64"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int64))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(int64))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 24, "int8"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int8))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(int8))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 25, "uint"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(uint))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 26, "uint128"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint128))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(uint128))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 27, "uint16"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint16))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(uint16))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 28, "uint256"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint256))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(uint256))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 29, "uint32"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint32))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(uint32))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 30, "uint64"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint64))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(uint64))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 31, "uint8"> : lit.struct <"DType" []>>, value: lit.struct <["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.dtype ) -> (lit.struct <"DType" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"DType.__init__" []>)>, mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]> : lit.struct <"DType" []>> : lit.struct <"DType" []>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block3v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "DType.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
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
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block10v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "DType.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "DType.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block11v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "DType.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block12v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "DType.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "DType.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier IntLiteral, mojito_symbol: builtin.string "IntLiteral", params: builtin.type kgen.generator <[pop.int_literal ], kgen.none , <[<"value", PosOrKw, NotVararg, Absent>] {}>, [Value<"IntLiteral", 0>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "__module$std$math$math$Ceilable", "Defaultable", "__module$std$math$math$Floorable", "Indexer", "Intable", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.int_literal", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block13v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block14v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "IntLiteral.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block15v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block16v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block17v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block18v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block19v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block20v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block21v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "IntLiteral.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block22v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "IntLiteral.__init__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block23v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "IntLiteral.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block24v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "IntLiteral.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block25v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block26v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "IntLiteral.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block27v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "IntLiteral.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block28v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "IntLiteral.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier R, mojito_symbol: builtin.string "R", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Deinitable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "close it", mojito_struct_decl: mojito.struct_decl <"index", [[Bool(false)]], [], [<"close", false>], true, [], [], []>]: <() -> ()>
    {
      ^block29v1():
        lit.struct_field () [] [name: builtin.string "x", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block30v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block31v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block32v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block33v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block34v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block35v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block36v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <"Absable", "Boolable", "__module$std$math$math$Ceilable", "__module$std$math$math$CeilDivable", "Comparable", "Defaultable", "__module$std$math$math$DivModable", "Equatable", "__module$std$math$math$Floorable", "Hashable", "Indexer", "Intable", "Roundable", "Sized", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable", "__module$std$builtin$int$_FromInt">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"_T", [Type(<"Self._T", 0, "length">)], lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>>], [<"_T", kgen.generator <[lit.struct <"SIMDLength" []>], kgen.none , <[<"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"Self._T", 0>]>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type >]>]: <() -> ()>
    {
      ^block37v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 0, "_Mask"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(bool))>]>)>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 1, "_mlir_type"> : kgen.type >, value: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 2, "MAX"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_or_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_or_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 3, "MAX_FINITE"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 4, "MIN"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_or_neg_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_or_neg_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 5, "MIN_FINITE"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 6, "max"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_or_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_or_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 7, "max_finite"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 8, "min"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_or_neg_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_or_neg_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 9, "min_finite"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block38v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMD.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block39v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block40v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block41v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block42v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block43v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block44v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Absable"]: <() -> ()>
        {
          ^block45v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__abs__$ov$", value: builtin.string "SIMD.__abs__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block46v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "SIMD.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block47v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMD.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMD.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMD.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMD.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block48v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "SIMD.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block49v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block50v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "SIMD.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block51v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMD.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block52v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "SIMD.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Roundable"]: <() -> ()>
        {
          ^block53v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$", value: builtin.string "SIMD.__round__$ov$"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$Int", value: builtin.string "SIMD.__round__$ov$Int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block54v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "SIMD.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block55v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$_FromInt"]: <() -> ()>
        {
          ^block56v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$Int$kw$from_int", value: builtin.string "SIMD.__init__$ov$Int$kw$from_int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$CeilDivable"]: <() -> ()>
        {
          ^block57v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceildiv__$ov$Self", value: builtin.string "SIMD.__ceildiv__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block58v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "SIMD.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$DivModable"]: <() -> ()>
        {
          ^block59v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__divmod__$ov$Self", value: builtin.string "SIMD.__divmod__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block60v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "SIMD.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block61v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "SIMD.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMDLength, mojito_symbol: builtin.string "SIMDLength", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Comparable", "Equatable", "ImplicitlyCopyable", "Indexer", "TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.simd_length", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>], [], []>]: <() -> ()>
    {
      ^block62v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type mojito.index ]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block63v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMDLength.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block64v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block65v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block66v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block67v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block68v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block69v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block70v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMDLength.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMDLength.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMDLength.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMDLength.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block71v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block72v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMDLength.__mlir_index__"]: <() -> ()>
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier R___init__, mojito_symbol: builtin.string "R.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"R" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"R" []>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block73v1(r1_v0: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, r3_v1: kgen.pointer <lit.struct <"R" []>, Known(0)>) !0:
        r2_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r2_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !2;
        pop.store (r1_v0, r2_v2) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !3;
        r0_v3 = pop.load (r2_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !4;
        r4_v4 = kgen.struct_gep (r3_v1) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !5;
        pop.store (r0_v3, r4_v4) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !6;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier R_close, mojito_symbol: builtin.string "R.close", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block74v1(r0_v5: kgen.pointer <lit.struct <"R" []>, Known(0)>) !7:
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier ignores, mojito_symbol: builtin.string "ignores", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block75v1(r3_v6: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) !8:
        r4_v7 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !9;
        pop.stack_alloc_lifetime_start (r4_v7) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        pop.store (r3_v6, r4_v7) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        r0_v8 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !10;
        r1_v9 = mojito.literal_materialize (r0_v8) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !11;
        r2_v10 = kgen.struct_create (r1_v9) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !12;
        hlcf.return r2_v10
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier constant, mojito_symbol: builtin.string "constant", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"constant", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block76v1():
        r10_v11 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"R" []>, Known(0)>)> !13;
        r0_v12 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !14;
        r1_v13 = mojito.literal_materialize (r0_v12) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !15;
        r2_v14 = kgen.struct_create (r1_v13) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !16;
        r14_v15 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"R" []>, Known(0)>)> !17;
        pop.stack_alloc_lifetime_start (r14_v15) [] []: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> ()> !18;
        r15_v16 = kgen.call (r2_v14, r14_v15) [] [callee: kgen.func_symbol <"R.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"R" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"R" []>, Known(0)>) -> (kgen.none )> !19;
        r3_v17 = pop.load (r14_v15) [] []: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> (lit.struct <"R" []>)> !20;
        pop.stack_alloc_lifetime_end (r14_v15) [] []: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> ()> !21;
        pop.stack_alloc_lifetime_start (r10_v11) [] []: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> ()> !22;
        pop.store (r3_v17, r10_v11) [] []: <(lit.struct <"R" []>, kgen.pointer <lit.struct <"R" []>, Known(0)>) -> ()> !23;
        hlcf.comptime_if () [] [conds: builtin.vec [mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Bool(true))>]]: <() -> ()>
        {
          ^block77v1():
            r4_v22 = mojito.pointer_convert (r10_v11) [] []: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> (lit.ref <lit.struct <"R" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !24;
            r5_v23 = kgen.call (r4_v22) [] [callee: kgen.func_symbol <"R.close", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"R" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !25;
            pop.stack_alloc_lifetime_end (r10_v11) [] []: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> ()> !26;
            hlcf.comptime_yield () [] []: <() -> ()>
        }
        
        {
          ^block78v1():
            r11_v24 = mojito.pointer_convert (r10_v11) [] []: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> (lit.ref <lit.struct <"R" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !27;
            r12_v25 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !28;
            r13_v26 = kgen.call_param (r11_v24) [] [callee: kgen.get_witness <mojito.param <kgen.type  | Constant(Type(lit.struct <"R" []>))>, "Deinitable", "__trait_dispatch.__deinit__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <lit.struct <"R" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !29;
            pop.stack_alloc_lifetime_end (r10_v11) [] []: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> ()> !30;
            hlcf.unreachable () [] []: <() -> ()>
        } !31;
        r6_v18 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !32;
        r7_v19 = mojito.literal_materialize (r6_v18) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !33;
        r8_v20 = kgen.struct_create (r7_v19) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !34;
        r9_v21 = kgen.call (r8_v20) [] [callee: kgen.func_symbol <"ignores", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !35;
        hlcf.return r9_v21
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block79v1():
        r1_v27 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !36;
        r0_v28 = kgen.call () [] [callee: kgen.func_symbol <"constant", [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)] : kgen.generator <[lit.trait <"AnyType">], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"constant", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, [<Some("T"), false, Absent>]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !37;
        pop.stack_alloc_lifetime_start (r1_v27) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !38;
        pop.store (r0_v28, r1_v27) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !39;
        pop.stack_alloc_lifetime_end (r1_v27) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !40;
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1, r3]]
!1 = @[name: "x", loc: (fused[fused<mojito.span <133, 134, Absent>>["index.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r2]]
!2 = @[fused[fused<mojito.span <133, 134, Absent>>["index.mojo": line: 0, column: 0]]], []
!3 = @[fused[fused<mojito.span <133, 134, Absent>>["index.mojo": line: 0, column: 0]]], []
!4 = @[fused[fused<mojito.span <133, 134, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <133, 134, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[fused<mojito.span <124, 134, Absent>>["index.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r4]]
!6 = @[fused[fused<mojito.span <124, 134, Absent>>["index.mojo": line: 0, column: 0]]], []
!7 = @[fused[?]], [builtin_given_names = builtin.given_names [r0]]
!8 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!9 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r4]]
!10 = @[fused[fused<mojito.span <218, 219, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <218, 219, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!11 = @[fused[fused<mojito.span <218, 219, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <218, 219, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!12 = @[fused[fused<mojito.span <218, 219, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <218, 219, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!13 = @[name: "r", loc: (fused[fused<mojito.span <269, 273, Absent>>["index.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r10]]
!14 = @[fused[fused<mojito.span <271, 272, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <271, 272, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!15 = @[fused[fused<mojito.span <271, 272, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <271, 272, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!16 = @[fused[fused<mojito.span <271, 272, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <271, 272, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!17 = @[fused[fused<mojito.span <269, 273, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <269, 273, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
!18 = @[fused[fused<mojito.span <269, 273, Absent>>["index.mojo": line: 0, column: 0]]], []
!19 = @[fused[fused<mojito.span <269, 273, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <269, 273, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r15]]
!20 = @[fused[fused<mojito.span <269, 273, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <269, 273, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!21 = @[fused[fused<mojito.span <269, 273, Absent>>["index.mojo": line: 0, column: 0]]], []
!22 = @[fused[fused<mojito.span <269, 273, Absent>>["index.mojo": line: 0, column: 0]]], []
!23 = @[fused[fused<mojito.span <269, 273, Absent>>["index.mojo": line: 0, column: 0]]], []
!24 = @[fused[fused<mojito.span <304, 305, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <304, 305, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!25 = @[fused[fused<mojito.span <304, 314, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <304, 314, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!26 = @[fused[fused<mojito.span <304, 314, Absent>>["index.mojo": line: 0, column: 0]]], []
!27 = @[fused[fused<mojito.span <274, 314, Absent>>["index.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r11]]
!28 = @[fused[fused<mojito.span <274, 314, Absent>>["index.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r12]]
!29 = @[fused[fused<mojito.span <274, 314, Absent>>["index.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r13]]
!30 = @[fused[fused<mojito.span <274, 314, Absent>>["index.mojo": line: 0, column: 0]]], []
!31 = @[fused[fused<mojito.span <274, 314, Absent>>["index.mojo": line: 0, column: 0]]], []
!32 = @[fused[fused<mojito.span <334, 335, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <334, 335, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!33 = @[fused[fused<mojito.span <334, 335, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <334, 335, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!34 = @[fused[fused<mojito.span <334, 335, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <334, 335, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!35 = @[fused[fused<mojito.span <326, 336, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <326, 336, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!36 = @[fused[fused<mojito.span <359, 374, Absent>>["index.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r1]]
!37 = @[fused[fused<mojito.span <359, 374, Absent>>["index.mojo": line: 0, column: 0], fused<mojito.span <359, 374, Absent>>["index.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!38 = @[fused[fused<mojito.span <359, 374, Absent>>["index.mojo": line: 0, column: 0]]], []
!39 = @[fused[fused<mojito.span <359, 374, Absent>>["index.mojo": line: 0, column: 0]]], []
!40 = @[fused[fused<mojito.span <359, 374, Absent>>["index.mojo": line: 0, column: 0]]], []
