builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <"Absable", "Boolable", "__module$std$math$math$Ceilable", "__module$std$math$math$CeilDivable", "Comparable", "Defaultable", "__module$std$math$math$DivModable", "Equatable", "__module$std$math$math$Floorable", "Hashable", "Indexer", "Intable", "Roundable", "Sized", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable", "__module$std$builtin$int$_FromInt">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"_T", [Type(<"Self._T", 0, "length">)], lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"Self._T", 0, "length">)>)]>>], [<"_T", kgen.generator <[lit.struct <"SIMDLength" []>], kgen.none , <[<"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"Self._T", 0>]>, <kgen.type  | TypeShape(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"Self._T", 0, "length">)>)]>)>>]>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 0, "_Mask"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(bool)]>)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 1, "_mlir_type"> : kgen.type >, value: builtin.type kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 2, "MAX"> : lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>>, value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | StructValue<["_mlir_value": <kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Op<simd_splat [<kgen.type  | TypeShape(kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)>)>, <kgen.simd <Known(1), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Field<<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_or_inf" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>, "_mlir_value">>]>>], <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [<kgen.type  | TypeShape(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_or_inf" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 3, "MAX_FINITE"> : lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>>, value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | StructValue<["_mlir_value": <kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Op<simd_splat [<kgen.type  | TypeShape(kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)>)>, <kgen.simd <Known(1), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Field<<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_finite" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>, "_mlir_value">>]>>], <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [<kgen.type  | TypeShape(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_finite" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 4, "MIN"> : lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>>, value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | StructValue<["_mlir_value": <kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Op<simd_splat [<kgen.type  | TypeShape(kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)>)>, <kgen.simd <Known(1), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Field<<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_or_neg_inf" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>, "_mlir_value">>]>>], <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [<kgen.type  | TypeShape(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_or_neg_inf" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 5, "MIN_FINITE"> : lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>>, value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | StructValue<["_mlir_value": <kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Op<simd_splat [<kgen.type  | TypeShape(kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)>)>, <kgen.simd <Known(1), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Field<<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_finite" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>, "_mlir_value">>]>>], <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [<kgen.type  | TypeShape(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_finite" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 6, "max"> : lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>>, value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | StructValue<["_mlir_value": <kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Op<simd_splat [<kgen.type  | TypeShape(kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)>)>, <kgen.simd <Known(1), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Field<<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_or_inf" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>, "_mlir_value">>]>>], <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [<kgen.type  | TypeShape(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_or_inf" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 7, "max_finite"> : lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>>, value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | StructValue<["_mlir_value": <kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Op<simd_splat [<kgen.type  | TypeShape(kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)>)>, <kgen.simd <Known(1), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Field<<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_finite" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>, "_mlir_value">>]>>], <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [<kgen.type  | TypeShape(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_finite" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 8, "min"> : lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>>, value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | StructValue<["_mlir_value": <kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Op<simd_splat [<kgen.type  | TypeShape(kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)>)>, <kgen.simd <Known(1), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Field<<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_or_neg_inf" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>, "_mlir_value">>]>>], <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [<kgen.type  | TypeShape(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_or_neg_inf" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 9, "min_finite"> : lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>>, value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | StructValue<["_mlir_value": <kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Op<simd_splat [<kgen.type  | TypeShape(kgen.simd <Expr(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)>)>, <kgen.simd <Known(1), Expr(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>)> | Field<<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_finite" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>, "_mlir_value">>]>>], <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [<kgen.type  | TypeShape(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | DeclRef(<"SIMD", 1, "length">)>)]>)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_finite" [<lit.struct <"DType" []> | DeclRef(<"SIMD", 0, "dtype">)>]>>]>>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block3v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMD.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "Absable"]: <() -> ()>
        {
          ^block10v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__abs__$ov$", value: builtin.string "SIMD.__abs__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block11v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "SIMD.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block12v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMD.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMD.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMD.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMD.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block13v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "SIMD.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block14v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block15v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "SIMD.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block16v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMD.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block17v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "SIMD.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Roundable"]: <() -> ()>
        {
          ^block18v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$", value: builtin.string "SIMD.__round__$ov$"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$Int", value: builtin.string "SIMD.__round__$ov$Int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block19v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "SIMD.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block20v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$_FromInt"]: <() -> ()>
        {
          ^block21v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$Int$kw$from_int", value: builtin.string "SIMD.__init__$ov$Int$kw$from_int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$CeilDivable"]: <() -> ()>
        {
          ^block22v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceildiv__$ov$Self", value: builtin.string "SIMD.__ceildiv__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block23v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "SIMD.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$DivModable"]: <() -> ()>
        {
          ^block24v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__divmod__$ov$Self", value: builtin.string "SIMD.__divmod__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block25v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "SIMD.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block26v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "SIMD.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Tuple, mojito_symbol: builtin.string "Tuple", params: builtin.type kgen.generator <[lit.trait <"Movable">, lit.struct <"TypeList" [Val(<lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>), Val(<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>)]>], kgen.none , <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Type<"Tuple", 0, Absent, Absent>, Value<"Tuple", 1>]>, canonicalTrait: builtin.type lit.trait <"Comparable", "Copyable", "Defaultable", "Equatable", "Hashable", "ImplicitlyCopyable", "Deinitable", "Movable", "RegisterPassable", "Sized", "Writable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "Use `deinit_with()` to explicitly destroy a `Tuple` with non-`Deinitable` elements", mojito_struct_decl: mojito.struct_decl <"std.builtin.tuple", [[And<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Comparable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Equatable">>], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Defaultable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Equatable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Hashable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">], [Bool(true)], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">], [Bool(true)], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Writable">]], [<"__copyinit__", "Tuple.__copyinit__">, <"__deinit__", "Tuple.__deinit__">, <"__moveinit__", "Tuple.__moveinit__">], [<"concat", false>, <"consume_elements", false>, <"deinit_with", false>, <"reverse", false>], true, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block27v1():
        lit.struct_field () [] [name: builtin.string "storage", type: builtin.type kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 0, "__unsafe_is_trivially_copyable"> : lit.struct <"Bool" []>>, value: kgen.param_expr <lit.struct <"Bool" []> | PackQuery<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, Predicate<Trivial(Copyable), true>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 1, "__unsafe_is_trivially_deinitable"> : lit.struct <"Bool" []>>, value: kgen.param_expr <lit.struct <"Bool" []> | PackQuery<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, Predicate<Trivial(Deinitable), true>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 2, "__unsafe_is_trivially_movable"> : lit.struct <"Bool" []>>, value: kgen.param_expr <lit.struct <"Bool" []> | PackQuery<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, Predicate<Trivial(Movable), true>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block28v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Tuple.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block29v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">, Bool(true), Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">]>]: <() -> ()>
        {
          ^block30v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">]>]: <() -> ()>
        {
          ^block31v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[And<Or<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">>, Eq<Expr(<lit.struct <"Bool" []> | PackQuery<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, Predicate<Trivial(Copyable), true>>>), Value(Bool(true))>>]>]: <() -> ()>
        {
          ^block32v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Or<Or<Or<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">>, Bool(true)>, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">>, Eq<Expr(<lit.struct <"Bool" []> | PackQuery<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, Predicate<Trivial(Movable), true>>>), Value(Bool(true))>>]>]: <() -> ()>
        {
          ^block33v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">, Eq<Expr(<lit.struct <"Bool" []> | PackQuery<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, Predicate<Trivial(Deinitable), true>>>), Value(Bool(true))>>]>]: <() -> ()>
        {
          ^block34v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block35v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Tuple.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Tuple.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Tuple.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Tuple.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Tuple.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Tuple.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block36v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Tuple.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block37v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Tuple.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Tuple.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block38v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Tuple.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block39v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "Tuple.__len__$ov$SelfRead"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block40v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Tuple.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Tuple.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier tuple_members, mojito_symbol: builtin.string "tuple_members", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"t", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block41v1(r11_v0: lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>) !0:
        r12_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r12_v1) [] []: <(kgen.pointer <lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>, Known(0)>) -> ()> !2;
        pop.store (r11_v0, r12_v1) [] []: <(lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>, kgen.pointer <lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>, Known(0)>) -> ()> !3;
        r0_v2 = mojito.pointer_convert (r12_v1) [] []: <(kgen.pointer <lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>, Known(0)>) -> (lit.ref <lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !4;
        r1_v3 = kgen.call (r0_v2) [] [callee: kgen.func_symbol <"Tuple.__getitem_param__", [Val(<kgen.simd <Known(1), Known(bool)> | Constant(Simd<bool [Bool(false)]>)>), Origin<Local(368), Origin>, Val(<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(1))>)] : kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>]>>>>)>, lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Binder(2) : lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>]>>>>)>, Known(0)>) -> (kgen.param <Expr(<lit.trait <"Movable"> | ListGet<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Tuple.__getitem_param__", 2, "idx">)>>>)>)>, <[Ref], <false, true>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>, <"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"Tuple.__getitem_param__", 0>, Origin<"Tuple.__getitem_param__", 1, 2, true, Absent>, Value<"Tuple.__getitem_param__", 2>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (lit.ref <lit.struct <"Bool" []>, Element<Local(368), Known(1)> : lit.origin <Known(false)>, Known(0)>)> !5;
        r2_v4 = pop.load (r1_v3) [] []: <(lit.ref <lit.struct <"Bool" []>, Element<Local(368), Known(1)> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)> !6;
        hlcf.if (r2_v4) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block42v1():
            r4_v8 = mojito.pointer_convert (r12_v1) [] []: <(kgen.pointer <lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>, Known(0)>) -> (lit.ref <lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !7;
            r5_v9 = kgen.call (r4_v8) [] [callee: kgen.func_symbol <"Tuple.__getitem_param__", [Val(<kgen.simd <Known(1), Known(bool)> | Constant(Simd<bool [Bool(false)]>)>), Origin<Local(368), Origin>, Val(<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(0))>)] : kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>]>>>>)>, lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Binder(2) : lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>]>>>>)>, Known(0)>) -> (kgen.param <Expr(<lit.trait <"Movable"> | ListGet<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Tuple.__getitem_param__", 2, "idx">)>>>)>)>, <[Ref], <false, true>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>, <"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"Tuple.__getitem_param__", 0>, Origin<"Tuple.__getitem_param__", 1, 2, true, Absent>, Value<"Tuple.__getitem_param__", 2>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Bool" []>)]>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Element<Local(368), Known(0)> : lit.origin <Known(false)>, Known(0)>)> !8;
            r6_v10 = pop.load (r5_v9) [] []: <(lit.ref <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Element<Local(368), Known(0)> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !9;
            hlcf.return r6_v10
        }
        
        {
          ^block43v1():
            hlcf.yield () [] []: <() -> ()>
        } !10;
        r8_v5 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !11;
        r9_v6 = mojito.literal_materialize (r8_v5) [] []: <(lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !12;
        r10_v7 = kgen.struct_create (r9_v6) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !13;
        hlcf.return r10_v7
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Tuple___getitem_param__, mojito_symbol: builtin.string "Tuple.__getitem_param__", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>]>>>>)>, lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Binder(2) : lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"Tuple.__getitem_param__", 0, "$self_is_mut">)>]>>>>)>, Known(0)>) -> (kgen.param <Expr(<lit.trait <"Movable"> | ListGet<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Tuple.__getitem_param__", 2, "idx">)>>>)>)>, <[Ref], <false, true>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>, <"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"Tuple.__getitem_param__", 0>, Origin<"Tuple.__getitem_param__", 1, 2, true, Absent>, Value<"Tuple.__getitem_param__", 2>]>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(<lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Known(0)>) -> (kgen.param <Expr(<lit.trait <"Movable"> | ListGet<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Tuple.__getitem_param__", 2, "idx">)>>>)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block44v1(r2_v11: kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(<lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Known(0)>) !14:
        kgen.param_assert () [] [message: kgen.param_expr <kgen.string  | Constant(Str("negative indexing is not supported, use e.g. `x[len(x) - 1]`"))>, cond: kgen.param_expr <lit.struct <"Bool" []> | Op<le [<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(0))>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Tuple.__getitem_param__", 2, "idx">)>]>>]: <() -> ()>;
        kgen.param_assert () [] [message: kgen.param_expr <kgen.string  | Constant(Str("index is out of bounds"))>, cond: kgen.param_expr <lit.struct <"Bool" []> | Op<lt [<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Tuple.__getitem_param__", 2, "idx">)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | PackQuery<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, Length>>]>>]: <() -> ()>;
        r0_v12 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Tuple.__getitem_param__", 2, "idx">)>]: <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !15;
        r3_v13 = kgen.struct_gep (r2_v11) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(<lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Known(0)>) -> (kgen.pointer <kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, Known(0)>)> !16;
        r4_v14 = kgen.struct_gep (r3_v13) [] [index: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Tuple.__getitem_param__", 2, "idx">)>]: <(kgen.pointer <kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, Known(0)>) -> (kgen.pointer <kgen.param <Expr(<lit.trait <"Movable"> | ListGet<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Tuple.__getitem_param__", 2, "idx">)>>>)>, Known(0)>)> !17;
        r1_v15 = mojito.pointer_convert (r4_v14) [] []: <(kgen.pointer <kgen.param <Expr(<lit.trait <"Movable"> | ListGet<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Tuple.__getitem_param__", 2, "idx">)>>>)>, Known(0)>) -> (lit.ref <kgen.param <Expr(<lit.trait <"Movable"> | ListGet<<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>, <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"Tuple.__getitem_param__", 2, "idx">)>>>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !18;
        hlcf.return r1_v15
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r11]]
!1 = @[name: "t", loc: (fused[fused<mojito.span <54, 55, Absent>>["cases.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r12]]
!2 = @[fused[fused<mojito.span <54, 55, Absent>>["cases.mojo": line: 0, column: 0]]], []
!3 = @[fused[fused<mojito.span <54, 55, Absent>>["cases.mojo": line: 0, column: 0]]], []
!4 = @[fused[fused<mojito.span <54, 55, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <54, 55, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[fused<mojito.span <54, 58, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <54, 58, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!6 = @[fused[fused<mojito.span <54, 58, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <54, 58, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!7 = @[fused[fused<mojito.span <75, 76, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <75, 76, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!8 = @[fused[fused<mojito.span <75, 79, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <75, 79, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!9 = @[fused[fused<mojito.span <75, 79, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <75, 79, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!10 = @[fused[fused<mojito.span <54, 58, Absent>>["cases.mojo": line: 0, column: 0]]], []
!11 = @[fused[fused<mojito.span <91, 92, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <91, 92, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!12 = @[fused[fused<mojito.span <91, 92, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <91, 92, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!13 = @[fused[fused<mojito.span <91, 92, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <91, 92, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!14 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
