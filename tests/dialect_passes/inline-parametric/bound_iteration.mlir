builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_Iterable, mojito_symbol: builtin.string "__module$std$iter$Iterable", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$Iterable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___iter___ov_SelfRef, mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorType" [Val(kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>]>>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$iter$Iterable.__iter__", 0>, Origin<"__module$std$iter$Iterable.__iter__", 1, false, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorType" [Val(kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>]>>)>, sourceName: builtin.string "__iter__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block3v1(v0: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_Iterator, mojito_symbol: builtin.string "__module$std$iter$Iterator", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterator">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$Iterator", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable", "Movable"]>]: <() -> ()>
    {
      ^block4v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___next___ov_, mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, <[Mut], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, sourceName: builtin.string "__next__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block5v1(v1: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_bounds_ov_, mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>)]>)>, sourceName: builtin.string "bounds", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block6v1(v2: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bool, mojito_symbol: builtin.string "Bool", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$enum$like$EnumLike", "Floatable", "Hashable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.bool", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block7v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Known(1), Known(bool)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 0, "MAX"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 1, "MIN"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 2, "__unsafe_is_trivially_copyable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 3, "__unsafe_is_trivially_deinitable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 4, "__unsafe_is_trivially_movable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 5, "_enum_is_exhaustive"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 6, "_sum_case_names"> : mojito.meta_tuple <(kgen.string , kgen.string )>>, value: mojito.param <mojito.meta_tuple <(kgen.string , kgen.string )> | Constant(Tuple[KgenString("False"), KgenString("True")])>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block8v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Bool.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block9v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block10v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block11v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block12v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block13v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block14v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block15v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Bool.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block16v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Bool.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Bool.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Bool.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Bool.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Bool.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Bool.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block17v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Bool.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Floatable"]: <() -> ()>
        {
          ^block18v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "Bool.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block19v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Bool.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block20v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "Bool.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block21v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$enum$like$EnumLike"]: <() -> ()>
        {
          ^block22v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", value: builtin.string "Bool._get_sum_discriminant"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Cell, mojito_symbol: builtin.string "Cell", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Copyable", "__module$std$iter$Iterable">, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"bound_iteration", [[Bool(true)], [Bool(true)]], [], [], false, [], [], [<"IteratorType", [Value(<"Cell.IteratorType", 0, "iterable_mut">), Origin(<"Cell.IteratorType", 1, "iterable_origin">)], lit.struct <"CellIter" [Val(kgen.param_decl_ref <"Cell.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Cell.IteratorType", 1, "iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Cell.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>>]>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Cell.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Cell.IteratorType", 0>, Origin<"Cell.IteratorType", 1, false, Absent>]>, kgen.type <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"Cell.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Cell.IteratorType", 1, "iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Cell.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type >]>]: <() -> ()>
    {
      ^block23v1():
        lit.struct_field () [] [name: builtin.string "x", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Cell", 0, "Element"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block24v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Cell.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block25v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block26v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block27v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block28v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block29v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block30v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterable"]: <() -> ()>
        {
          ^block31v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "Cell.__iter__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier CellIter, mojito_symbol: builtin.string "CellIter", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>], kgen.none , <[<"m", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"CellIter", 0>, Origin<"CellIter", 1, false, Absent>]>, canonicalTrait: builtin.type lit.trait <"Copyable", "__module$std$iter$Iterator">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"bound_iteration", [[Bool(true)], [Bool(true)]], [], [], false, [], [], [<"IteratorType", [Value(<"CellIter.IteratorType", 0, "vm">), Origin(<"CellIter.IteratorType", 1, "vo">)], lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"CellIter.IteratorType", 0, "vm"> : lit.struct <"Bool" []>)>], kgen.none , <[<"vm", Inferred, NotVararg, Absent>, <"vo", PosOrKw, NotVararg, Absent>] {}>, [Value<"CellIter.IteratorType", 0>, Origin<"CellIter.IteratorType", 1, false, Absent>]>, kgen.type <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>> : kgen.type >]>]: <() -> ()>
    {
      ^block32v1():
        lit.struct_field () [] [name: builtin.string "src", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "done", type: builtin.type lit.struct <"Bool" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"CellIter", 0, "Element"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block33v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "CellIter.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block34v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block35v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block36v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block37v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block38v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block39v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block40v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "CellIter.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "CellIter.bounds"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier CountIter, mojito_symbol: builtin.string "CountIter", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Copyable", "__module$std$iter$Iterator">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"bound_iteration", [[Bool(true)], [Bool(true)]], [], [], false, [], [], [<"IteratorType", [Value(<"CountIter.IteratorType", 0, "vm">), Origin(<"CountIter.IteratorType", 1, "vo">)], lit.struct <"CountIter" []>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"CountIter.IteratorType", 0, "vm"> : lit.struct <"Bool" []>)>], kgen.none , <[<"vm", Inferred, NotVararg, Absent>, <"vo", PosOrKw, NotVararg, Absent>] {}>, [Value<"CountIter.IteratorType", 0>, Origin<"CountIter.IteratorType", 1, false, Absent>]>, mojito.param <kgen.type  | Constant(Type(lit.struct <"CountIter" []>))>>]>]: <() -> ()>
    {
      ^block41v1():
        lit.struct_field () [] [name: builtin.string "i", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "n", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"CountIter", 0, "Element"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block42v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "CountIter.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block43v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block44v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block45v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block46v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block47v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block48v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block49v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "CountIter.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "CountIter.bounds"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Pointer, mojito_symbol: builtin.string "Pointer", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, lit.struct <"AddressSpace" []>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>, <"address_space", PosOrKw, NotVararg, Value(lit.struct <["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMDLength" []>) -> (lit.struct <"AddressSpace" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"AddressSpace.__init__" []>)>, mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>]> : lit.struct <"AddressSpace" []>> : lit.struct <"AddressSpace" []>)>] {}>, [Value<"Pointer", 0>, Type<"Pointer", 1, Absent, Absent>, Origin<"Pointer", 2, false, Absent>, Value<"Pointer", 3>]>, canonicalTrait: builtin.type lit.trait <"Comparable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.memory.pointer", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"_OriginCastType", [Value(<"Pointer._OriginCastType", 0, "target_mut">), Origin(<"Pointer._OriginCastType", 1, "target_origin">)], lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer._OriginCastType", 0, "target_mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Pointer._OriginCastType", 1, "target_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer._OriginCastType", 0, "target_mut"> : lit.struct <"Bool" []>)>>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>>, <"_with_origin", [Value(<"Pointer._with_origin", 0, "with_mut">), Origin(<"Pointer._with_origin", 1, "with_origin">)], lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer._with_origin", 0, "with_mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Pointer._with_origin", 1, "with_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer._with_origin", 0, "with_mut"> : lit.struct <"Bool" []>)>>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>>], [<"_OriginCastType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Pointer._OriginCastType", 0, "target_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"target_mut", Inferred, NotVararg, Absent>, <"target_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Pointer._OriginCastType", 0>, Origin<"Pointer._OriginCastType", 1, false, Absent>]>, kgen.type <lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer._OriginCastType", 0, "target_mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Pointer._OriginCastType", 1, "target_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer._OriginCastType", 0, "target_mut"> : lit.struct <"Bool" []>)>>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>> : kgen.type >, <"_with_origin", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Pointer._with_origin", 0, "with_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"with_mut", Inferred, NotVararg, Absent>, <"with_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Pointer._with_origin", 0>, Origin<"Pointer._with_origin", 1, false, Absent>]>, kgen.type <lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer._with_origin", 0, "with_mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Pointer._with_origin", 1, "with_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer._with_origin", 0, "with_mut"> : lit.struct <"Bool" []>)>>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>> : kgen.type >]>]: <() -> ()>
    {
      ^block50v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.pointer <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Pointer", 0, "_mlir_lit_ref"> : kgen.type >, value: builtin.type lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, kgen.param_decl_ref <"Pointer", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Pointer", 1, "_mlir_type"> : kgen.type >, value: builtin.type kgen.pointer <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block51v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Pointer.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block52v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block53v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block54v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block55v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block56v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block57v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block58v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Pointer.__eq__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Pointer.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Pointer.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Pointer.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Pointer.__lt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Pointer.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block59v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "Pointer.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block60v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Pointer.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Pointer.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <"Absable", "Boolable", "__module$std$math$math$Ceilable", "__module$std$math$math$CeilDivable", "Comparable", "Defaultable", "__module$std$math$math$DivModable", "Equatable", "__module$std$math$math$Floorable", "Hashable", "Indexer", "Intable", "Roundable", "Sized", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable", "__module$std$builtin$int$_FromInt">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"_T", [Type(<"Self._T", 0, "length">)], lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>>], [<"_T", kgen.generator <[lit.struct <"SIMDLength" []>], kgen.none , <[<"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"Self._T", 0>]>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type >]>]: <() -> ()>
    {
      ^block61v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 0, "_Mask"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(bool)]>)>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 1, "_mlir_type"> : kgen.type >, value: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 2, "MAX"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_or_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_or_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 3, "MAX_FINITE"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 4, "MIN"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_or_neg_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_or_neg_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 5, "MIN_FINITE"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block62v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMD.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block63v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block64v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block65v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block66v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block67v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block68v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Absable"]: <() -> ()>
        {
          ^block69v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__abs__$ov$", value: builtin.string "SIMD.__abs__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block70v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "SIMD.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block71v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMD.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMD.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMD.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMD.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block72v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "SIMD.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block73v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block74v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "SIMD.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block75v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMD.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block76v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "SIMD.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Roundable"]: <() -> ()>
        {
          ^block77v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$", value: builtin.string "SIMD.__round__$ov$"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$Int", value: builtin.string "SIMD.__round__$ov$Int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block78v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "SIMD.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block79v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$_FromInt"]: <() -> ()>
        {
          ^block80v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$Int$kw$from_int", value: builtin.string "SIMD.__init__$ov$Int$kw$from_int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$CeilDivable"]: <() -> ()>
        {
          ^block81v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceildiv__$ov$Self", value: builtin.string "SIMD.__ceildiv__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block82v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "SIMD.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$DivModable"]: <() -> ()>
        {
          ^block83v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__divmod__$ov$Self", value: builtin.string "SIMD.__divmod__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block84v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "SIMD.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block85v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "SIMD.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Up, mojito_symbol: builtin.string "Up", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Copyable", "__module$std$iter$Iterable">, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"bound_iteration", [[Bool(true)], [Bool(true)]], [], [], false, [], [], [<"IteratorType", [Value(<"Up.IteratorType", 0, "iterable_mut">), Origin(<"Up.IteratorType", 1, "iterable_origin">)], lit.struct <"CountIter" []>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Up.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Up.IteratorType", 0>, Origin<"Up.IteratorType", 1, false, Absent>]>, mojito.param <kgen.type  | Constant(Type(lit.struct <"CountIter" []>))>>]>]: <() -> ()>
    {
      ^block86v1():
        lit.struct_field () [] [name: builtin.string "n", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Up", 0, "Element"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block87v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Up.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block88v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block89v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block90v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block91v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block92v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block93v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterable"]: <() -> ()>
        {
          ^block94v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "Up.__iter__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_StopIteration, mojito_symbol: builtin.string "__module$std$iter$StopIteration", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.iter", [[Bool(true)], [Bool(true)]], [], [], false, [], [<"write_to", 1>], [], []>]: <() -> ()>
    {
      ^block95v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block96v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "__module$std$iter$StopIteration.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block97v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block98v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block99v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block100v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block101v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block102v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block103v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$iter$StopIteration.write_repr_to"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$iter$StopIteration.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier CountIter___iter__, mojito_symbol: builtin.string "CountIter.__iter__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.struct <"CountIter" []>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (lit.struct <"CountIter" []>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block104v1(r2_v3: kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) !0:
        r0_v4 = mojito.pointer_convert (r2_v3) [] []: <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (lit.ref <lit.struct <"CountIter" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !1;
        r1_v5 = kgen.call (r0_v4) [] [callee: kgen.func_symbol <"CountIter.copy", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"CountIter" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"CountIter" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"CountIter" []>)> !2;
        hlcf.return r1_v5
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier CountIter___next__, mojito_symbol: builtin.string "CountIter.__next__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"__module$std$iter$StopIteration" []>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Mut, ByrefError], <true, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Some(13), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block105v1(r12_v6: kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) !3:
        r13_v7 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>)> !4;
        r14_v8 = kgen.struct_gep (r12_v6) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !5;
        r0_v9 = pop.load (r14_v8) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !6;
        r15_v10 = kgen.struct_gep (r12_v6) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !7;
        r1_v11 = pop.load (r15_v10) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !8;
        r2_v12 = mojito.call_method (r0_v9, r1_v11) [] [mojito_method_call: mojito.method_call <"__ge__", Some("SIMD.__ge__$ov$Self"), false, Absent, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"Bool" []>)> !9;
        hlcf.if (r2_v12) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block106v1():
            r3_v21 = kgen.call () [] [callee: kgen.func_symbol <"__module$std$iter$StopIteration.__init__", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"__module$std$iter$StopIteration" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"__module$std$iter$StopIteration" []>)> !10;
            pop.store (r3_v21, r13_v7) [] []: <(lit.struct <"__module$std$iter$StopIteration" []>, kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()>;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block107v1():
            hlcf.yield () [] []: <() -> ()>
        };
        r16_v13 = kgen.struct_gep (r12_v6) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !11;
        r4_v14 = mojito.pointer_convert (r16_v13) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !12;
        r5_v15 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !13;
        r6_v16 = mojito.literal_materialize (r5_v15) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !14;
        r7_v17 = kgen.struct_create (r6_v16) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !15;
        r9_v18 = mojito.call_method (r4_v14, r7_v17) [] [mojito_method_call: mojito.method_call <"__iadd__", Some("SIMD.__iadd__"), false, Absent, true, Some(Mut), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.none )> !16;
        r17_v19 = kgen.struct_gep (r12_v6) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !17;
        r10_v20 = pop.load (r17_v19) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !18;
        hlcf.return r10_v20
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier CountIter_copy, mojito_symbol: builtin.string "CountIter.copy", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"CountIter" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (lit.struct <"CountIter" []>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block108v1(r3_v22: kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) !19:
        r2_v23 = pop.load (r3_v22) [] []: <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (lit.struct <"CountIter" []>)> !20;
        hlcf.return r2_v23
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier CountIter___init__, mojito_symbol: builtin.string "CountIter.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"CountIter" []>) -> (kgen.none )>, <[Unspelled, Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"i", PosOrKw, NotVararg, Absent>, <"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block109v1(r2_v24: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, r4_v25: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, r6_v26: kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) !21:
        r3_v27 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !22;
        pop.stack_alloc_lifetime_start (r3_v27) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r2_v24, r3_v27) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r5_v28 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !23;
        pop.stack_alloc_lifetime_start (r5_v28) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r4_v25, r5_v28) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r0_v29 = pop.load (r3_v27) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !24;
        r7_v30 = kgen.struct_gep (r6_v26) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !25;
        pop.store (r0_v29, r7_v30) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r1_v31 = pop.load (r5_v28) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !26;
        r8_v32 = kgen.struct_gep (r6_v26) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !27;
        pop.store (r1_v31, r8_v32) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Up___iter__, mojito_symbol: builtin.string "Up.__iter__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.struct <"CountIter" []>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Up" []>, Known(0)>) -> (lit.struct <"CountIter" []>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block110v1(r6_v33: kgen.pointer <lit.struct <"Up" []>, Known(0)>) !28:
        r0_v34 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !29;
        r1_v35 = mojito.literal_materialize (r0_v34) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !30;
        r2_v36 = kgen.struct_create (r1_v35) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !31;
        r7_v37 = kgen.struct_gep (r6_v33) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Up" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !32;
        r3_v38 = pop.load (r7_v37) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !33;
        r8_v39 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"CountIter" []>, Known(0)>)> !34;
        pop.stack_alloc_lifetime_start (r8_v39) [] []: <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> ()>;
        r9_v40 = kgen.call (r2_v36, r3_v38, r8_v39) [] [callee: kgen.func_symbol <"CountIter.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"CountIter" []>) -> (kgen.none )>, <[Unspelled, Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"i", PosOrKw, NotVararg, Absent>, <"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (kgen.none )> !35;
        r5_v41 = pop.load (r8_v39) [] []: <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> (lit.struct <"CountIter" []>)> !36;
        pop.stack_alloc_lifetime_end (r8_v39) [] []: <(kgen.pointer <lit.struct <"CountIter" []>, Known(0)>) -> ()>;
        hlcf.return r5_v41
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Up_copy, mojito_symbol: builtin.string "Up.copy", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Up" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Up" []>, Known(0)>) -> (lit.struct <"Up" []>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block111v1(r3_v42: kgen.pointer <lit.struct <"Up" []>, Known(0)>) !37:
        r2_v43 = pop.load (r3_v42) [] []: <(kgen.pointer <lit.struct <"Up" []>, Known(0)>) -> (lit.struct <"Up" []>)> !38;
        hlcf.return r2_v43
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Up___init__, mojito_symbol: builtin.string "Up.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"Up" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"Up" []>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block112v1(r1_v44: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, r3_v45: kgen.pointer <lit.struct <"Up" []>, Known(0)>) !39:
        r2_v46 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !40;
        pop.stack_alloc_lifetime_start (r2_v46) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r1_v44, r2_v46) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r0_v47 = pop.load (r2_v46) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !41;
        r4_v48 = kgen.struct_gep (r3_v45) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Up" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !42;
        pop.store (r0_v47, r4_v48) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier CellIter___iter__, mojito_symbol: builtin.string "CellIter.__iter__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block113v1(r2_v49: kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !43:
        r0_v50 = mojito.pointer_convert (r2_v49) [] []: <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.ref <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !44;
        r1_v51 = kgen.call (r0_v50) [] [callee: kgen.func_symbol <"CellIter.copy", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>)> !45;
        hlcf.return r1_v51
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier CellIter___next__, mojito_symbol: builtin.string "CellIter.__next__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"__module$std$iter$StopIteration" []>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Mut, ByrefError], <true, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Some(11), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block114v1(r10_v52: kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !46:
        r11_v53 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>)> !47;
        r12_v54 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Bool" []>, Known(0)>)> !48;
        r13_v55 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.ref <lit.struct <"Cell" []>, kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>, Known(0)>, Known(0)>)> !49;
        r14_v56 = kgen.struct_gep (r10_v52) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"Bool" []>, Known(0)>)> !50;
        r0_v57 = pop.load (r14_v56) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !51;
        hlcf.if (r0_v57) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block115v1():
            r1_v68 = kgen.call () [] [callee: kgen.func_symbol <"__module$std$iter$StopIteration.__init__", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"__module$std$iter$StopIteration" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"__module$std$iter$StopIteration" []>)> !52;
            pop.store (r1_v68, r11_v53) [] []: <(lit.struct <"__module$std$iter$StopIteration" []>, kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()>;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block116v1():
            r15_v69 = kgen.struct_gep (r10_v52) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"Bool" []>, Known(0)>)> !53;
            hlcf.yield () [] []: <() -> ()>
        };
        r2_v58 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !54;
        pop.stack_alloc_lifetime_start (r12_v54) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()>;
        pop.store (r2_v58, r12_v54) [] []: <(lit.struct <"Bool" []>, kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()>;
        r3_v59 = pop.load (r12_v54) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !55;
        pop.stack_alloc_lifetime_end (r12_v54) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()>;
        r16_v60 = kgen.struct_gep (r10_v52) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"Bool" []>, Known(0)>)> !56;
        pop.store (r3_v59, r16_v60) [] []: <(lit.struct <"Bool" []>, kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()>;
        r17_v61 = kgen.struct_gep (r10_v52) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>)> !57;
        r5_v62 = pop.load (r17_v61) [] []: <(kgen.pointer <lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>) -> (lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !58;
        r7_v63 = kgen.call (r5_v62) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, kgen.param_decl_ref <"Pointer", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>)>, <[Unspelled], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>) -> (lit.ref <lit.struct <"Cell" []>, kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>, Known(0)>)> !59;
        pop.stack_alloc_lifetime_start (r13_v55) [] []: <(kgen.pointer <lit.ref <lit.struct <"Cell" []>, kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>, Known(0)>, Known(0)>) -> ()>;
        pop.store (r7_v63, r13_v55) [] []: <(lit.ref <lit.struct <"Cell" []>, kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>, Known(0)>, kgen.pointer <lit.ref <lit.struct <"Cell" []>, kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>, Known(0)>, Known(0)>) -> ()>;
        r18_v64 = pop.load (r13_v55) [] []: <(kgen.pointer <lit.ref <lit.struct <"Cell" []>, kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>, Known(0)>, Known(0)>) -> (lit.ref <lit.struct <"Cell" []>, kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>, Known(0)>)> !60;
        r19_v65 = lit.ref_to_pointer (r18_v64) [] []: <(lit.ref <lit.struct <"Cell" []>, kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>, Known(0)>) -> (kgen.pointer <lit.struct <"Cell" []>, Known(0)>)> !61;
        r20_v66 = kgen.struct_gep (r19_v65) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !62;
        r8_v67 = pop.load (r20_v66) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !63;
        pop.stack_alloc_lifetime_end (r13_v55) [] []: <(kgen.pointer <lit.ref <lit.struct <"Cell" []>, kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>, Known(0)>, Known(0)>) -> ()>;
        hlcf.return r8_v67
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier CellIter_copy, mojito_symbol: builtin.string "CellIter.copy", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block117v1(r3_v70: kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !64:
        r2_v71 = pop.load (r3_v70) [] []: <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>)> !65;
        hlcf.return r2_v71
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier CellIter___init__, mojito_symbol: builtin.string "CellIter.__init__", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, lit.struct <"Bool" []>, lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, <[Unspelled, Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"src", PosOrKw, NotVararg, Absent>, <"done", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"m", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"CellIter", 0>, Origin<"CellIter", 1, false, Absent>]>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, lit.struct <"Bool" []>, kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block118v1(r2_v72: lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, r4_v73: lit.struct <"Bool" []>, r6_v74: kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !66:
        r3_v75 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>)> !67;
        pop.stack_alloc_lifetime_start (r3_v75) [] []: <(kgen.pointer <lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>) -> ()>;
        pop.store (r2_v72, r3_v75) [] []: <(lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, kgen.pointer <lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>) -> ()>;
        r5_v76 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Bool" []>, Known(0)>)> !68;
        pop.stack_alloc_lifetime_start (r5_v76) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()>;
        pop.store (r4_v73, r5_v76) [] []: <(lit.struct <"Bool" []>, kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()>;
        r0_v77 = pop.load (r3_v75) [] []: <(kgen.pointer <lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>) -> (lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !69;
        r7_v78 = kgen.struct_gep (r6_v74) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>)> !70;
        pop.store (r0_v77, r7_v78) [] []: <(lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, kgen.pointer <lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>) -> ()>;
        r1_v79 = pop.load (r5_v76) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !71;
        r8_v80 = kgen.struct_gep (r6_v74) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"Bool" []>, Known(0)>)> !72;
        pop.store (r1_v79, r8_v80) [] []: <(lit.struct <"Bool" []>, kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Cell___iter__, mojito_symbol: builtin.string "Cell.__iter__", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>, Known(0)>) -> (lit.struct <"CellIter" [Val(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>]>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Cell.__iter__", 0>, Origin<"Cell.__iter__", 1, false, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (lit.struct <"CellIter" [Val(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block119v1(r7_v81: kgen.pointer <lit.struct <"Cell" []>, Known(0)>) !73:
        r8_v82 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Bool" []>, Known(0)>)> !74;
        r1_v83 = mojito.pointer_convert (r7_v81) [] []: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (lit.ref <lit.struct <"Cell" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !75;
        r0_v84 = pop.load (r1_v83) [] []: <(lit.ref <lit.struct <"Cell" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Cell" []>)> !76;
        r2_v85 = mojito.pointer_convert (r7_v81) [] []: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (lit.ref <lit.struct <"Cell" []>, lit.origin_union [] : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>, Known(0)>)> !77;
        r3_v86 = kgen.call (r2_v85) [] [callee: kgen.func_symbol <"Pointer.__init__$ov$T$AnyType$kw$to", [Val(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)] : kgen.generator <[lit.struct <"Bool" []>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, lit.struct <"AddressSpace" []>], kgen.func <builtin.function <(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>) -> (lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Pointer", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>)>, <[Ref], <false, false>, <0, Default>>, <[<"to", Kw, NotVararg, Absent>] {}>>, <[<"mut", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>, <"address_space", PosOrKw, NotVararg, Value(lit.struct <["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMDLength" []>) -> (lit.struct <"AddressSpace" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"AddressSpace.__init__" []>)>, mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>]> : lit.struct <"AddressSpace" []>> : lit.struct <"AddressSpace" []>)>] {}>, [Value<"Pointer", 0>, Type<"Pointer", 1, Absent, Absent>, Origin<"Pointer", 2, false, Absent>, Value<"Pointer", 3>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Cell" []>, lit.origin_union [] : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>, Known(0)>) -> (lit.struct <"Pointer" [Val(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !78;
        r4_v87 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> (lit.struct <"Bool" []>)> !79;
        pop.stack_alloc_lifetime_start (r8_v82) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()>;
        pop.store (r4_v87, r8_v82) [] []: <(lit.struct <"Bool" []>, kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()>;
        r5_v88 = pop.load (r8_v82) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !80;
        pop.stack_alloc_lifetime_end (r8_v82) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()>;
        r9_v89 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>]>, Known(0)>)> !81;
        pop.stack_alloc_lifetime_start (r9_v89) [] []: <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> ()>;
        r10_v90 = kgen.call (r3_v86, r5_v88, r9_v89) [] [callee: kgen.func_symbol <"CellIter.__init__", [Val(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>] : kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.struct <"Pointer" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, lit.struct <"Bool" []>, lit.struct <"CellIter" [Val(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"CellIter", 1, "o"> : lit.origin <Expr(kgen.param_decl_ref <"CellIter", 0, "m"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, <[Unspelled, Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"src", PosOrKw, NotVararg, Absent>, <"done", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"m", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"CellIter", 0>, Origin<"CellIter", 1, false, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Pointer" [Val(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>), Ty(lit.struct <"Cell" []>), Origin<kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, lit.struct <"Bool" []>, kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.none )> !82;
        r6_v91 = pop.load (r9_v89) [] []: <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"CellIter" [Val(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>]>)> !83;
        pop.stack_alloc_lifetime_end (r9_v89) [] []: <(kgen.pointer <lit.struct <"CellIter" [Val(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Cell.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Cell.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> ()>;
        hlcf.return r6_v91
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Cell_copy, mojito_symbol: builtin.string "Cell.copy", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Cell" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (lit.struct <"Cell" []>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block120v1(r3_v92: kgen.pointer <lit.struct <"Cell" []>, Known(0)>) !84:
        r2_v93 = pop.load (r3_v92) [] []: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (lit.struct <"Cell" []>)> !85;
        hlcf.return r2_v93
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Cell___init__, mojito_symbol: builtin.string "Cell.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"Cell" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block121v1(r1_v94: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, r3_v95: kgen.pointer <lit.struct <"Cell" []>, Known(0)>) !86:
        r2_v96 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !87;
        pop.stack_alloc_lifetime_start (r2_v96) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r1_v94, r2_v96) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r0_v97 = pop.load (r2_v96) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !88;
        r4_v98 = kgen.struct_gep (r3_v95) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !89;
        pop.store (r0_v97, r4_v98) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier count, mojito_symbol: builtin.string "count", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"count", 0, Absent, Absent>]>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block122v1(r19_v99: kgen.pointer <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, Known(0)>) !90:
        r20_v100 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !91;
        r21_v101 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, mojito.local_origin <344> : lit.origin <Known(false)>, Known(0)>, Known(0)>)> !92;
        r22_v102 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>, Known(0)>)> !93;
        r23_v103 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, Known(0)>)> !94;
        r24_v104 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, Known(0)>)> !95;
        r0_v105 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !96;
        r1_v106 = mojito.literal_materialize (r0_v105) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !97;
        r2_v107 = kgen.struct_create (r1_v106) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !98;
        pop.stack_alloc_lifetime_start (r20_v100) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r2_v107, r20_v100) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r3_v108 = mojito.pointer_convert (r19_v99) [] []: <(kgen.pointer <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, mojito.local_origin <344> : lit.origin <Known(false)>, Known(0)>)> !99;
        pop.stack_alloc_lifetime_start (r21_v101) [] []: <(kgen.pointer <lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, mojito.local_origin <344> : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> ()>;
        pop.store (r3_v108, r21_v101) [] []: <(lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, mojito.local_origin <344> : lit.origin <Known(false)>, Known(0)>, kgen.pointer <lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, mojito.local_origin <344> : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> ()>;
        r26_v109 = pop.load (r21_v101) [] []: <(kgen.pointer <lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, mojito.local_origin <344> : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, mojito.local_origin <344> : lit.origin <Known(false)>, Known(0)>)> !100;
        r27_v110 = lit.ref_to_pointer (r26_v109) [] []: <(lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, mojito.local_origin <344> : lit.origin <Known(false)>, Known(0)>) -> (kgen.pointer <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, Known(0)>)> !101;
        r5_v111 = mojito.pointer_convert (r27_v110) [] []: <(kgen.pointer <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !102;
        r6_v112 = kgen.call_param (r5_v111) [] [callee: kgen.get_witness <kgen.type <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>> : kgen.type , "__module$std$iter$Iterable", "__trait_dispatch.__iter__$ov$SelfRef"> : kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorType" [Val(kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : lit.struct <"Bool" []>)>>]>>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$iter$Iterable.__iter__", 0>, Origin<"__module$std$iter$Iterable.__iter__", 1, false, Absent>]>, mojito_call_param: mojito.call_param <true, false, Absent, false, Absent, kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.none , <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$iter$Iterable.__iter__", 0>, Origin<"__module$std$iter$Iterable.__iter__", 1, false, Absent>]>, [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>], Absent, []>]: <(lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>)> !103;
        pop.stack_alloc_lifetime_end (r21_v101) [] []: <(kgen.pointer <lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, mojito.local_origin <344> : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> ()>;
        pop.stack_alloc_lifetime_start (r22_v102) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>, Known(0)>) -> ()>;
        pop.store (r6_v112, r22_v102) [] []: <(kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>, kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>, Known(0)>) -> ()>;
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block123v1():
            r25_v114 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>)> !104;
            lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Some(25)]>]: <() -> ()>
            {
              ^block124v1():
                r8_v125 = mojito.pointer_convert (r22_v102) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>, Known(0)>) -> (lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !105;
                pop.stack_alloc_lifetime_start (r25_v114) [] []: <(kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()>;
                r10_v126, r9_v127 = kgen.call_param (r8_v125, r25_v114) [] [callee: kgen.get_witness <kgen.type <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>> : kgen.type , "__module$std$iter$Iterator", "__trait_dispatch.__next__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, <[Mut], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, CopyIteratorReference(Absent), true, Some(Mut), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>)> !106;
                hlcf.if (r10_v126) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block125v1():
                    r28_v128 = mojito.pointer_convert (r22_v102) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>, Known(0)>) -> (lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !107;
                    r29_v129 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !108;
                    r30_v130 = kgen.call_param (r28_v128) [] [callee: kgen.get_witness <kgen.type <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>> : kgen.type , "Deinitable", "__trait_dispatch.__deinit__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !109;
                    pop.stack_alloc_lifetime_end (r22_v102) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<mojito.local_origin <344> : lit.origin <Known(false)>>]>>, Known(0)>) -> ()>;
                    pop.stack_alloc_lifetime_end (r25_v114) [] []: <(kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()>;
                    lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
                }
                
                {
                  ^block126v1():
                    hlcf.yield () [] []: <() -> ()>
                };
                pop.stack_alloc_lifetime_start (r24_v104) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, Known(0)>) -> ()>;
                pop.store (r9_v127, r24_v104) [] []: <(kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, Known(0)>) -> ()>;
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block127v1():
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block128v1():
                hlcf.unreachable () [] []: <() -> ()>
            }
            
            {
              ^block129v1():
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            };
            r31_v115 = pop.load (r24_v104) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, Known(0)>) -> (kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>)> !110;
            r11_v116 = mojito.value_move (r31_v115) [] []: <(kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>) -> (kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>)> !111;
            pop.stack_alloc_lifetime_end (r24_v104) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, Known(0)>) -> ()>;
            pop.stack_alloc_lifetime_start (r23_v103) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, Known(0)>) -> ()>;
            pop.store (r11_v116, r23_v103) [] []: <(kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, Known(0)>) -> ()>;
            r32_v117 = mojito.pointer_convert (r23_v103) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, Known(0)>) -> (lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !112;
            r33_v118 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !113;
            r34_v119 = kgen.call_param (r32_v117) [] [callee: kgen.get_witness <kgen.type <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>> : kgen.type , "Deinitable", "__trait_dispatch.__deinit__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !114;
            pop.stack_alloc_lifetime_end (r23_v103) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, "Element" []>>, Known(0)>) -> ()>;
            r12_v120 = mojito.pointer_convert (r20_v100) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !115;
            r13_v121 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !116;
            r14_v122 = mojito.literal_materialize (r13_v121) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !117;
            r15_v123 = kgen.struct_create (r14_v122) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !118;
            r17_v124 = mojito.call_method (r12_v120, r15_v123) [] [mojito_method_call: mojito.method_call <"__iadd__", Some("SIMD.__iadd__"), false, Absent, true, Some(Mut), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.none )> !119;
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        };
        r18_v113 = pop.load (r20_v100) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !120;
        pop.stack_alloc_lifetime_end (r20_v100) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        hlcf.return r18_v113
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier up_count, mojito_symbol: builtin.string "up_count", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Up" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"u", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Up" []>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block130v1(r2_v131: kgen.pointer <lit.struct <"Up" []>, Known(0)>) !121:
        r0_v132 = mojito.pointer_convert (r2_v131) [] []: <(kgen.pointer <lit.struct <"Up" []>, Known(0)>) -> (lit.ref <lit.struct <"Up" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !122;
        r1_v133 = kgen.call (r0_v132) [] [callee: kgen.func_symbol <"count", [Ty(lit.struct <"Up" []>)] : kgen.generator <[lit.trait <"__module$std$iter$Iterable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"count", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Up" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !123;
        hlcf.return r1_v133
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier cell_count, mojito_symbol: builtin.string "cell_count", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Cell" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block131v1(r2_v134: kgen.pointer <lit.struct <"Cell" []>, Known(0)>) !124:
        r0_v135 = mojito.pointer_convert (r2_v134) [] []: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (lit.ref <lit.struct <"Cell" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !125;
        r1_v136 = kgen.call (r0_v135) [] [callee: kgen.func_symbol <"count", [Ty(lit.struct <"Cell" []>)] : kgen.generator <[lit.trait <"__module$std$iter$Iterable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"count", 0, "T"> ["__module$std$iter$Iterable"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"count", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Cell" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !126;
        hlcf.return r1_v136
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Pointer___getitem___ov_, mojito_symbol: builtin.string "Pointer.__getitem__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, kgen.param_decl_ref <"Pointer", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>)>, <[Unspelled], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, kgen.param_decl_ref <"Pointer", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>)>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Pointer___init___ov_T_AnyType_kw_to, mojito_symbol: builtin.string "Pointer.__init__$ov$T$AnyType$kw$to", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, lit.struct <"AddressSpace" []>], kgen.func <builtin.function <(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>) -> (lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Pointer", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>)>, <[Ref], <false, false>, <0, Default>>, <[<"to", Kw, NotVararg, Absent>] {}>>, <[<"mut", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>, <"address_space", PosOrKw, NotVararg, Value(lit.struct <["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMDLength" []>) -> (lit.struct <"AddressSpace" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"AddressSpace.__init__" []>)>, mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>]> : lit.struct <"AddressSpace" []>> : lit.struct <"AddressSpace" []>)>] {}>, [Value<"Pointer", 0>, Type<"Pointer", 1, Absent, Absent>, Origin<"Pointer", 2, false, Absent>, Value<"Pointer", 3>]>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>) -> (lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Pointer", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier __module_std_iter_StopIteration___init__, mojito_symbol: builtin.string "__module$std$iter$StopIteration.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"__module$std$iter$StopIteration" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"__module$std$iter$StopIteration" []>)>, mojito_fn_decl: mojito.fn_decl <false, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!1 = @[fused[?, fused<mojito.span <317, 321, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, fused<mojito.span <317, 328, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?]], [builtin_given_names = builtin.given_names [r12]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!6 = @[fused[?, fused<mojito.span <397, 403, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!8 = @[fused[?, fused<mojito.span <407, 413, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!9 = @[fused[?, fused<mojito.span <397, 413, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!10 = @[fused[?, fused<mojito.span <433, 448, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!12 = @[fused[?, fused<mojito.span <457, 463, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!13 = @[fused[?, fused<mojito.span <467, 468, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!14 = @[fused[?, fused<mojito.span <467, 468, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!15 = @[fused[?, fused<mojito.span <467, 468, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!16 = @[fused[?, fused<mojito.span <457, 463, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!18 = @[fused[?, fused<mojito.span <484, 490, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!19 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!20 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!21 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r2, r4, r6]]
!22 = @[name: "i", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r3]]
!23 = @[name: "n", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r5]]
!24 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!25 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!26 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!27 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!28 = @[fused[?]], [builtin_given_names = builtin.given_names [r6]]
!29 = @[fused[?, fused<mojito.span <793, 794, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!30 = @[fused[?, fused<mojito.span <793, 794, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!31 = @[fused[?, fused<mojito.span <793, 794, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!32 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!33 = @[fused[?, fused<mojito.span <796, 802, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!34 = @[fused[?, fused<mojito.span <783, 803, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!35 = @[fused[?, fused<mojito.span <783, 803, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!36 = @[fused[?, fused<mojito.span <783, 803, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!37 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!38 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!39 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1, r3]]
!40 = @[name: "n", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r2]]
!41 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!42 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!43 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!44 = @[fused[?, fused<mojito.span <1120, 1124, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!45 = @[fused[?, fused<mojito.span <1120, 1131, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!46 = @[fused[?]], [builtin_given_names = builtin.given_names [r10]]
!47 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!48 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!49 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!50 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!51 = @[fused[?, fused<mojito.span <1200, 1209, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!52 = @[fused[?, fused<mojito.span <1229, 1244, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!53 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!54 = @[fused[?, fused<mojito.span <1265, 1269, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!55 = @[fused[?, fused<mojito.span <1265, 1269, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!56 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!57 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!58 = @[fused[?, fused<mojito.span <1285, 1293, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!59 = @[fused[?, fused<mojito.span <1285, 1295, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!60 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!61 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r19]]
!62 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r20]]
!63 = @[fused[?, fused<mojito.span <1285, 1297, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!64 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!65 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!66 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r2, r4, r6]]
!67 = @[name: "src", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r3]]
!68 = @[name: "done", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r5]]
!69 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!70 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!71 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!72 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!73 = @[fused[?]], [builtin_given_names = builtin.given_names [r7]]
!74 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!75 = @[fused[?, fused<mojito.span <1628, 1632, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!76 = @[fused[?, fused<mojito.span <1628, 1632, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!77 = @[fused[?, fused<mojito.span <1628, 1632, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!78 = @[fused[?, fused<mojito.span <1617, 1633, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!79 = @[fused[?, fused<mojito.span <1635, 1640, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!80 = @[fused[?, fused<mojito.span <1635, 1640, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!81 = @[fused[?, fused<mojito.span <1608, 1641, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!82 = @[fused[?, fused<mojito.span <1608, 1641, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!83 = @[fused[?, fused<mojito.span <1608, 1641, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!84 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!85 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!86 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1, r3]]
!87 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r2]]
!88 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!89 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!90 = @[fused[?]], [builtin_given_names = builtin.given_names [r19]]
!91 = @[name: "n", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r20]]
!92 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r21]]
!93 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r22]]
!94 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r23]]
!95 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r24]]
!96 = @[fused[?, fused<mojito.span <1719, 1720, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!97 = @[fused[?, fused<mojito.span <1719, 1720, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!98 = @[fused[?, fused<mojito.span <1719, 1720, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!99 = @[fused[?, fused<mojito.span <1734, 1735, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!100 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r26]]
!101 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r27]]
!102 = @[fused[?, fused<mojito.span <0, 0, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!103 = @[fused[?, fused<mojito.span <0, 0, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!104 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r25]]
!105 = @[fused[?, fused<mojito.span <0, 0, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!106 = @[fused[?, fused<mojito.span <0, 0, Absent>>["bound_iteration.mojo": line: 0, column: 0], fused<mojito.span <0, 0, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10, r9]]
!107 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r28]]
!108 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r29]]
!109 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r30]]
!110 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r31]]
!111 = @[fused[?, fused<mojito.span <0, 0, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!112 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r32]]
!113 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r33]]
!114 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r34]]
!115 = @[fused[?, fused<mojito.span <1745, 1746, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!116 = @[fused[?, fused<mojito.span <1750, 1751, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
!117 = @[fused[?, fused<mojito.span <1750, 1751, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
!118 = @[fused[?, fused<mojito.span <1750, 1751, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r15]]
!119 = @[fused[?, fused<mojito.span <1745, 1746, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!120 = @[fused[?, fused<mojito.span <1763, 1764, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r18]]
!121 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!122 = @[fused[?, fused<mojito.span <1812, 1813, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!123 = @[fused[?, fused<mojito.span <1806, 1814, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!124 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!125 = @[fused[?, fused<mojito.span <1866, 1867, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!126 = @[fused[?, fused<mojito.span <1860, 1868, Absent>>["bound_iteration.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
