builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bool, mojito_symbol: builtin.string "Bool", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$enum$like$EnumLike", "Floatable", "Hashable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.bool", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Known(1), Known(bool)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 0, "MAX"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 1, "MIN"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 2, "__unsafe_is_trivially_copyable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 3, "__unsafe_is_trivially_deinitable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 4, "__unsafe_is_trivially_movable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 5, "_enum_is_exhaustive"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 6, "_sum_case_names"> : mojito.meta_tuple <(kgen.string , kgen.string )>>, value: mojito.param <mojito.meta_tuple <(kgen.string , kgen.string )> | Constant(Tuple[mojito.param <kgen.string  | Constant(KgenString("False"))>, mojito.param <kgen.string  | Constant(KgenString("True"))>])>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 7, "max"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 8, "min"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block3v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Bool.copy"]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block10v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Bool.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block11v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Bool.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Bool.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Bool.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Bool.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Bool.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Bool.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block12v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Bool.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Floatable"]: <() -> ()>
        {
          ^block13v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "Bool.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block14v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Bool.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block15v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "Bool.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block16v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$enum$like$EnumLike"]: <() -> ()>
        {
          ^block17v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", value: builtin.string "Bool._get_sum_discriminant"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier DType, mojito_symbol: builtin.string "DType", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Equatable", "Hashable", "ImplicitlyCopyable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.dtype", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block18v1():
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
          ^block19v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "DType.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block20v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block21v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block22v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block23v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block24v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block25v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block26v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "DType.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "DType.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block27v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "DType.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block28v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "DType.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "DType.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Error, mojito_symbol: builtin.string "Error", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"ImplicitlyCopyable", "Writable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.builtin.error", [[Bool(true)], [Bool(true)]], [<"__copyinit__", "Error.__copyinit__">, <"__deinit__", "Error.__deinit__">, <"__moveinit__", "Error.__moveinit__">], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block29v1():
        lit.struct_field () [] [name: builtin.string "_error", type: builtin.type lit.struct <"__module$std$string$String" []>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block30v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Error.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block31v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block32v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block33v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block34v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block35v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block36v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block37v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Error.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Error.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier IntLiteral, mojito_symbol: builtin.string "IntLiteral", params: builtin.type kgen.generator <[pop.int_literal ], kgen.none , <[<"value", PosOrKw, NotVararg, Absent>] {}>, [Value<"IntLiteral", 0>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "__module$std$math$math$Ceilable", "Defaultable", "__module$std$math$math$Floorable", "Indexer", "Intable", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.int_literal", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block38v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block39v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "IntLiteral.copy"]: <() -> ()>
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
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block46v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "IntLiteral.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block47v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "IntLiteral.__init__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block48v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "IntLiteral.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block49v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "IntLiteral.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block50v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block51v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "IntLiteral.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block52v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "IntLiteral.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block53v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "IntLiteral.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <"Absable", "Boolable", "__module$std$math$math$Ceilable", "__module$std$math$math$CeilDivable", "Comparable", "Defaultable", "__module$std$math$math$DivModable", "Equatable", "__module$std$math$math$Floorable", "Hashable", "Indexer", "Intable", "Roundable", "Sized", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable", "__module$std$builtin$int$_FromInt">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"_T", [Type(<"Self._T", 0, "length">)], lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>>], [<"_T", kgen.generator <[lit.struct <"SIMDLength" []>], kgen.none , <[<"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"Self._T", 0>]>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type >]>]: <() -> ()>
    {
      ^block54v1():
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
          ^block55v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMD.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block56v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block57v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block58v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block59v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block60v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block61v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Absable"]: <() -> ()>
        {
          ^block62v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__abs__$ov$", value: builtin.string "SIMD.__abs__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block63v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "SIMD.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block64v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMD.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMD.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMD.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMD.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block65v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "SIMD.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block66v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block67v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "SIMD.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block68v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMD.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block69v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "SIMD.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Roundable"]: <() -> ()>
        {
          ^block70v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$", value: builtin.string "SIMD.__round__$ov$"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$Int", value: builtin.string "SIMD.__round__$ov$Int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block71v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "SIMD.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block72v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$_FromInt"]: <() -> ()>
        {
          ^block73v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$Int$kw$from_int", value: builtin.string "SIMD.__init__$ov$Int$kw$from_int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$CeilDivable"]: <() -> ()>
        {
          ^block74v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceildiv__$ov$Self", value: builtin.string "SIMD.__ceildiv__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block75v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "SIMD.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$DivModable"]: <() -> ()>
        {
          ^block76v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__divmod__$ov$Self", value: builtin.string "SIMD.__divmod__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block77v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "SIMD.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block78v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "SIMD.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMDLength, mojito_symbol: builtin.string "SIMDLength", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Comparable", "Equatable", "ImplicitlyCopyable", "Indexer", "TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.simd_length", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>], [], []>]: <() -> ()>
    {
      ^block79v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type mojito.index ]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block80v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMDLength.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block81v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block82v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block83v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block84v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block85v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block86v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block87v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMDLength.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMDLength.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMDLength.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMDLength.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block88v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block89v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMDLength.__mlir_index__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier StringLiteral, mojito_symbol: builtin.string "StringLiteral", params: builtin.type kgen.generator <[kgen.string ], kgen.none , <[<"value", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringLiteral", 0>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Defaultable", "__module$std$builtin$floatable$FloatableRaising", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.string_literal", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [<"_from", [Type(<"StringLiteral._from", 0, "s">)], lit.struct <"StringLiteral" [Val(kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(mojito.meta_tuple <()>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, lit.struct <"ParameterList" []>) -> (kgen.string )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$collections$string$string$span$_get_kgen_string" []>)>, mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>, kgen.param_decl_ref <"StringLiteral._from", 0, "s"> : lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, mojito.param <lit.struct <"ParameterList" []> | Constant(Struct<"ParameterList" []>)>]> : kgen.string )]>>], [<"_from", kgen.generator <[lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>], kgen.none , <[<"s", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringLiteral._from", 0>]>, kgen.type <lit.struct <"StringLiteral" [Val(kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(mojito.meta_tuple <()>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, lit.struct <"ParameterList" []>) -> (kgen.string )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$collections$string$string$span$_get_kgen_string" []>)>, mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>, kgen.param_decl_ref <"StringLiteral._from", 0, "s"> : lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, mojito.param <lit.struct <"ParameterList" []> | Constant(Struct<"ParameterList" []>)>]> : kgen.string )]>> : kgen.type >]>]: <() -> ()>
    {
      ^block90v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block91v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "StringLiteral.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block92v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block93v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block94v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block95v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block96v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block97v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block98v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "StringLiteral.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block99v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "StringLiteral.__init__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block100v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringLiteral.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringLiteral.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block101v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "StringLiteral.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block102v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "StringLiteral.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block103v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "StringLiteral.__fspath__"]: <() -> ()>
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier fail, mojito_symbol: builtin.string "fail", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"c", false>]>, mojito_body: mojito.body <Var(1), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block104v1(v0: lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>):
        v1 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v2 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r1", false>]: <() -> (lit.ref <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        r0_v3 = lit.ref_load (v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !0;
        hlcf.if (r0_v3) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block105v1():
            r1_v4 = kgen.param_constant () [] [value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]> | Constant(Str("x"))>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>)> !1;
            lit.ref_store (r1_v4, v2) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>), false>]: <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>, lit.ref <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !2;
            r2_v5 = lit.ref_load (v2) [] [mojito_place: mojito.place <Some(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>), Some(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>), Absent>]: <(lit.ref <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>)> !3;
            r3_v6 = kgen.call (r2_v5) [] [callee: kgen.func_symbol <"Error.__init__$ov$StringLiteral$V$value$value", [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)] : kgen.generator <[kgen.string ], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Error.__init__@decl1", 0, "$value_value"> : kgen.string )]>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"value", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"$value_value", Inferred, NotVararg, Absent>] {}>, [Value<"Error.__init__@decl1", 0>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>) -> (lit.struct <"Error" []>)> !4;
            lit.ref_store (r3_v6, v1) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Error" []>), false>]: <(lit.struct <"Error" []>, lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !5;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block106v1():
            hlcf.yield () [] []: <() -> ()>
        } !6;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier g, mojito_symbol: builtin.string "g", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"x", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block107v1(v7: lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>):
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"c", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block108v1(v8: lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>):
        v9 = lit.var_decl () [] [mojito_var: mojito.var <"$try_error0", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v10 = lit.var_decl () [] [mojito_var: mojito.var <"$try_error1", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v11 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r1", false>]: <() -> (lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v12 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r8", false>]: <() -> (lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        mojito.var_declare (v9) [] []: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !7;
        lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Var(1)]>]: <() -> ()>
        {
          ^block109v1():
            mojito.var_declare (v10) [] []: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !8;
            lit.try () [] [label: builtin.string "try<1>", mojito_try_error_slots: mojito.try_error_slots <[Var(2)]>]: <() -> ()>
            {
              ^block110v1():
                r0_v13 = lit.ref_load (v8) [] [mojito_place: mojito.place <Some(lit.struct <"Bool" []>), Some(lit.struct <"Bool" []>), Absent>]: <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !9;
                r2_v14, r1_v15 = kgen.call (r0_v13, v10) [] [callee: kgen.func_symbol <"fail", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Bool" []>, lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !10;
                hlcf.if (r2_v14) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block111v1():
                    lit.ownership_mark_initialized (v10) [] [mojito_place: mojito.place <Some(lit.struct <"Error" []>), Some(lit.struct <"Error" []>), Absent>]: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !11;
                    lit.try_raise () [] [label: builtin.string "try<1>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
                }
                
                {
                  ^block112v1():
                    hlcf.yield () [] []: <() -> ()>
                } !12;
                lit.ref_store (r1_v15, v11) [] [mojito_var_store: mojito.var_store <Some(kgen.none ), false>]: <(kgen.none , lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !13;
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block113v1():
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block114v1():
                r10_v16 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !14;
                r11_v17 = mojito.literal_materialize (r10_v16) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !15;
                r12_v18 = kgen.struct_create (r11_v17) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !16;
                r13_v19 = kgen.call (r12_v18) [] [callee: kgen.func_symbol <"g", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )> !17;
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block115v1():
                r3_v20 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !18;
                r4_v21 = mojito.literal_materialize (r3_v20) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !19;
                r5_v22 = kgen.struct_create (r4_v21) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !20;
                r6_v23 = kgen.call (r5_v22) [] [callee: kgen.func_symbol <"g", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )> !21;
                r7_v24 = lit.ref_load (v8) [] [mojito_place: mojito.place <Some(lit.struct <"Bool" []>), Some(lit.struct <"Bool" []>), Absent>]: <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !22;
                r9_v25, r8_v26 = kgen.call (r7_v24, v9) [] [callee: kgen.func_symbol <"fail", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Bool" []>, lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !23;
                hlcf.if (r9_v25) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block116v1():
                    lit.ownership_mark_initialized (v9) [] [mojito_place: mojito.place <Some(lit.struct <"Error" []>), Some(lit.struct <"Error" []>), Absent>]: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !24;
                    lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
                }
                
                {
                  ^block117v1():
                    hlcf.yield () [] []: <() -> ()>
                } !25;
                lit.ref_store (r8_v26, v12) [] [mojito_var_store: mojito.var_store <Some(kgen.none ), false>]: <(kgen.none , lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !26;
                lit.try_yield () [] []: <() -> ()>
            } !27;
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block118v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block119v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block120v1():
            r14_v27 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !28;
            r15_v28 = mojito.literal_materialize (r14_v27) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !29;
            r16_v29 = kgen.struct_create (r15_v28) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !30;
            r17_v30 = kgen.call (r16_v29) [] [callee: kgen.func_symbol <"g", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )> !31;
            lit.try_yield () [] []: <() -> ()>
        } !32;
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Error___init___ov_StringLiteral_V_value_value, mojito_symbol: builtin.string "Error.__init__$ov$StringLiteral$V$value$value", funcTypeGenerator: builtin.type kgen.generator <[kgen.string ], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Error.__init__@decl1", 0, "$value_value"> : kgen.string )]>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"value", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"$value_value", Inferred, NotVararg, Absent>] {}>, [Value<"Error.__init__@decl1", 0>]>, inlineLevel: builtin.integer <1: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Error.__init__@decl1", 0, "$value_value"> : kgen.string )]>, lit.struct <"Error" []>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <228, 229, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <228, 229, Some(0)>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[fused<mojito.span <251, 254, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <251, 254, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[fused<mojito.span <245, 255, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!3 = @[fused[fused<mojito.span <251, 254, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <251, 254, Some(2)>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[fused<mojito.span <245, 255, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <245, 255, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!5 = @[fused[fused<mojito.span <228, 229, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!6 = @[fused[fused<mojito.span <228, 229, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!7 = @[fused[fused<mojito.span <304, 453, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!8 = @[fused[fused<mojito.span <317, 428, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!9 = @[fused[fused<mojito.span <339, 340, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <339, 340, Some(0)>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!10 = @[fused[fused<mojito.span <334, 341, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <334, 341, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <334, 341, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2, r1]]
!11 = @[fused[fused<mojito.span <334, 341, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!12 = @[fused[fused<mojito.span <334, 341, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!13 = @[fused[fused<mojito.span <334, 341, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!14 = @[fused[fused<mojito.span <426, 427, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <426, 427, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!15 = @[fused[fused<mojito.span <426, 427, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <426, 427, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!16 = @[fused[fused<mojito.span <426, 427, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <426, 427, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!17 = @[fused[fused<mojito.span <424, 428, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <424, 428, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
!18 = @[fused[fused<mojito.span <372, 373, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <372, 373, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!19 = @[fused[fused<mojito.span <372, 373, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <372, 373, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!20 = @[fused[fused<mojito.span <372, 373, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <372, 373, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!21 = @[fused[fused<mojito.span <370, 374, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <370, 374, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!22 = @[fused[fused<mojito.span <392, 393, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <392, 393, Some(0)>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!23 = @[fused[fused<mojito.span <375, 394, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <375, 394, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <375, 394, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9, r8]]
!24 = @[fused[fused<mojito.span <375, 394, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!25 = @[fused[fused<mojito.span <375, 394, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!26 = @[fused[fused<mojito.span <375, 394, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!27 = @[fused[fused<mojito.span <317, 428, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
!28 = @[fused[fused<mojito.span <451, 452, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <451, 452, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
!29 = @[fused[fused<mojito.span <451, 452, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <451, 452, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r15]]
!30 = @[fused[fused<mojito.span <451, 452, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <451, 452, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r16]]
!31 = @[fused[fused<mojito.span <449, 453, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0], fused<mojito.span <449, 453, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!32 = @[fused[fused<mojito.span <304, 453, Absent>>["raise_to_outer_try_crosses_finally.mojo": line: 0, column: 0]]], []
