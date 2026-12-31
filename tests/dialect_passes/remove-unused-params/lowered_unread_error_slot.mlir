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
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Error, mojito_symbol: builtin.string "Error", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"ImplicitlyCopyable", "Writable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.builtin.error", [[Bool(true)], [Bool(true)]], [<"__copyinit__", "Error.__copyinit__">, <"__deinit__", "Error.__deinit__">, <"__moveinit__", "Error.__moveinit__">], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block13v1():
        lit.struct_field () [] [name: builtin.string "_error", type: builtin.type lit.struct <"__module$std$string$String" []>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block14v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Error.copy"]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block18v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block19v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block20v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block21v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Error.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Error.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier IntLiteral, mojito_symbol: builtin.string "IntLiteral", params: builtin.type kgen.generator <[pop.int_literal ], kgen.none , <[<"value", PosOrKw, NotVararg, Absent>] {}>, [Value<"IntLiteral", 0>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "__module$std$math$math$Ceilable", "Defaultable", "__module$std$math$math$Floorable", "Indexer", "Intable", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.int_literal", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block22v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block23v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "IntLiteral.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block24v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block25v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block26v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block27v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block28v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block29v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block30v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "IntLiteral.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block31v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "IntLiteral.__init__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block32v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "IntLiteral.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block33v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "IntLiteral.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block34v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block35v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "IntLiteral.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block36v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "IntLiteral.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block37v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "IntLiteral.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Origin, mojito_symbol: builtin.string "Origin", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"_mlir_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Origin", 0>, Origin<"Origin", 1, true, Absent>]>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.origin", [[Bool(true)]], [], [], false, [], [], [<"_get_element", kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.none , <[<"index", PosOrKw, NotVararg, Absent>] {}>, [Value<"Origin._get_element", 0>]>, lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>>, <"_get_owned_interior", kgen.generator <[kgen.string , lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>], kgen.none , <[<"$value_name", Inferred, NotVararg, Absent>, <"name", PosOrKw, NotVararg, Absent>] {}>, [Value<"Origin._get_owned_interior", 0>, Value<"Origin._get_owned_interior", 1>]>, lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>>]>]: <() -> ()>
    {
      ^block38v1():
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Origin", 0, "_subtree"> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>>, value: lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block39v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Origin.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block40v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block41v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block42v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block43v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block44v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block45v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <"Absable", "Boolable", "__module$std$math$math$Ceilable", "__module$std$math$math$CeilDivable", "Comparable", "Defaultable", "__module$std$math$math$DivModable", "Equatable", "__module$std$math$math$Floorable", "Hashable", "Indexer", "Intable", "Roundable", "Sized", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable", "__module$std$builtin$int$_FromInt">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"_T", [Type(<"Self._T", 0, "length">)], lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>>], [<"_T", kgen.generator <[lit.struct <"SIMDLength" []>], kgen.none , <[<"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"Self._T", 0>]>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type >]>]: <() -> ()>
    {
      ^block46v1():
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
          ^block47v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMD.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block48v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block49v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block50v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block51v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block52v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block53v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Absable"]: <() -> ()>
        {
          ^block54v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__abs__$ov$", value: builtin.string "SIMD.__abs__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block55v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "SIMD.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block56v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMD.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMD.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMD.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMD.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block57v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "SIMD.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block58v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block59v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "SIMD.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block60v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMD.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block61v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "SIMD.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Roundable"]: <() -> ()>
        {
          ^block62v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$", value: builtin.string "SIMD.__round__$ov$"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$Int", value: builtin.string "SIMD.__round__$ov$Int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block63v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "SIMD.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block64v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$_FromInt"]: <() -> ()>
        {
          ^block65v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$Int$kw$from_int", value: builtin.string "SIMD.__init__$ov$Int$kw$from_int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$CeilDivable"]: <() -> ()>
        {
          ^block66v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceildiv__$ov$Self", value: builtin.string "SIMD.__ceildiv__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block67v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "SIMD.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$DivModable"]: <() -> ()>
        {
          ^block68v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__divmod__$ov$Self", value: builtin.string "SIMD.__divmod__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block69v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "SIMD.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block70v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "SIMD.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMDLength, mojito_symbol: builtin.string "SIMDLength", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Comparable", "Equatable", "ImplicitlyCopyable", "Indexer", "TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.simd_length", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>], [], []>]: <() -> ()>
    {
      ^block71v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type mojito.index ]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block72v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMDLength.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block73v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block74v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block75v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block76v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block77v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block78v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block79v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMDLength.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMDLength.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMDLength.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMDLength.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block80v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block81v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMDLength.__mlir_index__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier StringLiteral, mojito_symbol: builtin.string "StringLiteral", params: builtin.type kgen.generator <[kgen.string ], kgen.none , <[<"value", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringLiteral", 0>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Defaultable", "__module$std$builtin$floatable$FloatableRaising", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.string_literal", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [<"_from", [Type(<"StringLiteral._from", 0, "s">)], lit.struct <"StringLiteral" [Val(kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(mojito.meta_tuple <()>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, lit.struct <"ParameterList" []>) -> (kgen.string )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$collections$string$string$span$_get_kgen_string" []>)>, mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>, kgen.param_decl_ref <"StringLiteral._from", 0, "s"> : lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, mojito.param <lit.struct <"ParameterList" []> | Constant(Struct<"ParameterList" []>)>]> : kgen.string )]>>], [<"_from", kgen.generator <[lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>], kgen.none , <[<"s", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringLiteral._from", 0>]>, kgen.type <lit.struct <"StringLiteral" [Val(kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(mojito.meta_tuple <()>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, lit.struct <"ParameterList" []>) -> (kgen.string )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$collections$string$string$span$_get_kgen_string" []>)>, mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>, kgen.param_decl_ref <"StringLiteral._from", 0, "s"> : lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, mojito.param <lit.struct <"ParameterList" []> | Constant(Struct<"ParameterList" []>)>]> : kgen.string )]>> : kgen.type >]>]: <() -> ()>
    {
      ^block82v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block83v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "StringLiteral.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block84v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block85v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block86v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block87v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block88v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block89v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block90v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "StringLiteral.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block91v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "StringLiteral.__init__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block92v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringLiteral.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringLiteral.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block93v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "StringLiteral.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block94v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "StringLiteral.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block95v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "StringLiteral.__fspath__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier StringSpan, mojito_symbol: builtin.string "StringSpan", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringSpan", 0>, Origin<"StringSpan", 1, true, Absent>, Origin<"StringSpan", 2, false, Some(<"StringSpan", 1, "$_mlir_origin_origin">)>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Defaultable", "Equatable", "__module$std$builtin$floatable$FloatableRaising", "Hashable", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "Writable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.string", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block96v1():
        lit.struct_field () [] [name: builtin.string "_data", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Origin<lit.interior_origin <kgen.param_decl_ref <"StringSpan", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(0))>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"StringSpan", 0, "Immutable"> : kgen.type >, value: builtin.type lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"StringSpan", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"StringSpan", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block97v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "StringSpan.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block98v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block99v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block100v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block101v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block102v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block103v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block104v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "StringSpan.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block105v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "StringSpan.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block106v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "StringSpan.__eq__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "StringSpan.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block107v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "StringSpan.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block108v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringSpan.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringSpan.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block109v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "StringSpan.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block110v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "StringSpan.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block111v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "StringSpan.__fspath__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_string_String, mojito_symbol: builtin.string "__module$std$string$String", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$floatable$FloatableRaising", "Hashable", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "Writable", "Writer">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.string", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [<"__copyinit__", "__module$std$string$String.__copyinit__">, <"__deinit__", "__module$std$string$String.__deinit__">, <"__moveinit__", "__module$std$string$String.__moveinit__">], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>, <"write", 1>], [], [<"_InteriorOrigin", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>], kgen.none , <[<"$mut_origin", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$string$String._InteriorOrigin", 0>, Origin<"__module$std$string$String._InteriorOrigin", 1, true, Absent>, Origin<"__module$std$string$String._InteriorOrigin", 2, false, Some(<"__module$std$string$String._InteriorOrigin", 1, "$_mlir_origin_origin">)>]>, lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 1, "$_mlir_origin_origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>>]>]: <() -> ()>
    {
      ^block112v1():
        lit.struct_field () [] [name: builtin.string "_ptr_or_data", type: builtin.type lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Origin<lit.origin_union [] : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(0))>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_len_or_data", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_capacity_or_data", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 0, "ASCII_LETTERS"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"))>)]> | Constant(Str("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 1, "ASCII_LOWERCASE"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("abcdefghijklmnopqrstuvwxyz"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("abcdefghijklmnopqrstuvwxyz"))>)]> | Constant(Str("abcdefghijklmnopqrstuvwxyz"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 2, "ASCII_UPPERCASE"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("ABCDEFGHIJKLMNOPQRSTUVWXYZ"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("ABCDEFGHIJKLMNOPQRSTUVWXYZ"))>)]> | Constant(Str("ABCDEFGHIJKLMNOPQRSTUVWXYZ"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 3, "DIGITS"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789"))>)]> | Constant(Str("0123456789"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 4, "FLAG_HAS_NUL_TERMINATOR"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2305843009213693952"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2305843009213693952"))>)]> | Constant(IntLiteral("2305843009213693952"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 5, "FLAG_IS_INLINE"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("9223372036854775808"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("9223372036854775808"))>)]> | Constant(IntLiteral("9223372036854775808"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 6, "FLAG_IS_REF_COUNTED"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4611686018427387904"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4611686018427387904"))>)]> | Constant(IntLiteral("4611686018427387904"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 7, "HEX_DIGITS"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789abcdefABCDEF"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789abcdefABCDEF"))>)]> | Constant(Str("0123456789abcdefABCDEF"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 8, "INLINE_CAPACITY"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("23"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("23"))>)]> | Constant(IntLiteral("23"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 9, "INLINE_LENGTH_MASK"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2233785415175766016"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2233785415175766016"))>)]> | Constant(IntLiteral("2233785415175766016"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 10, "INLINE_LENGTH_START"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("56"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("56"))>)]> | Constant(IntLiteral("56"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 11, "OCT_DIGITS"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("01234567"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("01234567"))>)]> | Constant(Str("01234567"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 12, "PRINTABLE"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ \t\n\r\u{b}\u{c}"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ \t\n\r\u{b}\u{c}"))>)]> | Constant(Str("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ \t\n\r\u{b}\u{c}"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 13, "PUNCTUATION"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"))>)]> | Constant(Str("!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 14, "REF_COUNT_SIZE"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>)]> | Constant(IntLiteral("8"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 15, "_flag_has_nul_terminator"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2305843009213693952"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2305843009213693952"))>)]> | Constant(IntLiteral("2305843009213693952"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 16, "_flag_is_inline"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("9223372036854775808"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("9223372036854775808"))>)]> | Constant(IntLiteral("9223372036854775808"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 17, "_flag_is_ref_counted"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4611686018427387904"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4611686018427387904"))>)]> | Constant(IntLiteral("4611686018427387904"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 18, "_inline_capacity"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("23"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("23"))>)]> | Constant(IntLiteral("23"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 19, "_inline_length_mask"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2233785415175766016"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2233785415175766016"))>)]> | Constant(IntLiteral("2233785415175766016"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 20, "_inline_length_start"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("56"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("56"))>)]> | Constant(IntLiteral("56"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 21, "_ref_count_size"> : lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>)]>>, value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>)]> | Constant(IntLiteral("8"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 22, "ascii_letters"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"))>)]> | Constant(Str("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 23, "ascii_lowercase"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("abcdefghijklmnopqrstuvwxyz"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("abcdefghijklmnopqrstuvwxyz"))>)]> | Constant(Str("abcdefghijklmnopqrstuvwxyz"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 24, "ascii_uppercase"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("ABCDEFGHIJKLMNOPQRSTUVWXYZ"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("ABCDEFGHIJKLMNOPQRSTUVWXYZ"))>)]> | Constant(Str("ABCDEFGHIJKLMNOPQRSTUVWXYZ"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 25, "digits"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789"))>)]> | Constant(Str("0123456789"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 26, "hex_digits"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789abcdefABCDEF"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789abcdefABCDEF"))>)]> | Constant(Str("0123456789abcdefABCDEF"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 27, "oct_digits"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("01234567"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("01234567"))>)]> | Constant(Str("01234567"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 28, "printable"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ \t\n\r\u{b}\u{c}"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ \t\n\r\u{b}\u{c}"))>)]> | Constant(Str("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~ \t\n\r\u{b}\u{c}"))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$string$String", 29, "punctuation"> : lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"))>)]>>, value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"))>)]> | Constant(Str("!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"))>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block113v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "__module$std$string$String.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block114v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block115v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block116v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block117v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block118v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block119v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block120v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "__module$std$string$String.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block121v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "__module$std$string$String.__eq__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "__module$std$string$String.__ge__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "__module$std$string$String.__gt__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "__module$std$string$String.__le__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "__module$std$string$String.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "__module$std$string$String.__ne__$ov$String"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block122v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "__module$std$string$String.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block123v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "__module$std$string$String.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block124v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$string$String.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$string$String.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writer"]: <() -> ()>
        {
          ^block125v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write$ov$$u2A$Ts$Writable$ctv0", value: builtin.string "__module$std$string$String.write$ov$$u2A$Ts$Writable$ctv0"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_string$ov$StringSpan$$u24$mut$u5F$string$Bool", value: builtin.string "__module$std$string$String.write_string"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block126v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "__module$std$string$String.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block127v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "__module$std$string$String.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block128v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "__module$std$string$String.__fspath__"]: <() -> ()>
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier ignores, mojito_symbol: builtin.string "ignores", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block129v1(r3_v0: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) !0:
        r4_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r4_v1) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        pop.store (r3_v0, r4_v1) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        r0_v2 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !2;
        r1_v3 = mojito.literal_materialize (r0_v2) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !3;
        r2_v4 = kgen.struct_create (r1_v3) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !4;
        hlcf.return r2_v4
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier caller, mojito_symbol: builtin.string "caller", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Error" []>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Some(4), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block130v1():
        r4_v5 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Error" []>, Known(0)>)> !5;
        r0_v6 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !6;
        r1_v7 = mojito.literal_materialize (r0_v6) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !7;
        r2_v8 = kgen.struct_create (r1_v7) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !8;
        r3_v9 = kgen.call (r2_v8) [] [callee: kgen.func_symbol <"ignores", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !9;
        hlcf.return r3_v9
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Error" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_body: mojito.body <Some(3), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block131v1():
        r2_v10 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !10;
        r3_v11 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Error" []>, Known(0)>)> !11;
        r1_v12, r0_v13 = kgen.call (r3_v11) [] [callee: kgen.func_symbol <"caller", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Error" []>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.pointer <lit.struct <"Error" []>, Known(0)>) -> (lit.struct <"Bool" []>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !12;
        hlcf.if (r1_v12) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block132v1():
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block133v1():
            hlcf.yield () [] []: <() -> ()>
        } !13;
        pop.stack_alloc_lifetime_start (r2_v10) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !14;
        pop.store (r0_v13, r2_v10) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !15;
        pop.stack_alloc_lifetime_end (r2_v10) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !16;
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r4]]
!2 = @[fused[fused<mojito.span <39, 40, Absent>>["slot.mojo": line: 0, column: 0], fused<mojito.span <39, 40, Absent>>["slot.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <39, 40, Absent>>["slot.mojo": line: 0, column: 0], fused<mojito.span <39, 40, Absent>>["slot.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[fused<mojito.span <39, 40, Absent>>["slot.mojo": line: 0, column: 0], fused<mojito.span <39, 40, Absent>>["slot.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!6 = @[fused[fused<mojito.span <90, 91, Absent>>["slot.mojo": line: 0, column: 0], fused<mojito.span <90, 91, Absent>>["slot.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!7 = @[fused[fused<mojito.span <90, 91, Absent>>["slot.mojo": line: 0, column: 0], fused<mojito.span <90, 91, Absent>>["slot.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!8 = @[fused[fused<mojito.span <90, 91, Absent>>["slot.mojo": line: 0, column: 0], fused<mojito.span <90, 91, Absent>>["slot.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!9 = @[fused[fused<mojito.span <82, 92, Absent>>["slot.mojo": line: 0, column: 0], fused<mojito.span <82, 92, Absent>>["slot.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!10 = @[fused[fused<mojito.span <122, 130, Absent>>["slot.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r2]]
!11 = @[fused[fused<mojito.span <122, 130, Absent>>["slot.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r3]]
!12 = @[fused[fused<mojito.span <122, 130, Absent>>["slot.mojo": line: 0, column: 0], fused<mojito.span <122, 130, Absent>>["slot.mojo": line: 0, column: 0], fused<mojito.span <122, 130, Absent>>["slot.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1, r0]]
!13 = @[fused[fused<mojito.span <122, 130, Absent>>["slot.mojo": line: 0, column: 0]]], []
!14 = @[fused[fused<mojito.span <122, 130, Absent>>["slot.mojo": line: 0, column: 0]]], []
!15 = @[fused[fused<mojito.span <122, 130, Absent>>["slot.mojo": line: 0, column: 0]]], []
!16 = @[fused[fused<mojito.span <122, 130, Absent>>["slot.mojo": line: 0, column: 0]]], []
