builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier IntLiteral, mojito_symbol: builtin.string "IntLiteral", params: builtin.type kgen.generator <[pop.int_literal ], kgen.none , <[<"value", PosOrKw, NotVararg, Absent>] {}>, [Value<"IntLiteral", 0>]>, canonicalTrait: builtin.type lit.trait <"__module$std$math$math$Ceilable", "Defaultable", "__module$std$math$math$Floorable", "Indexer", "Intable", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.int_literal", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block3v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "IntLiteral.copy"]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block10v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "IntLiteral.__init__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block11v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "IntLiteral.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block12v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "IntLiteral.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block13v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_repr_to"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_to"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block14v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "IntLiteral.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block15v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "IntLiteral.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block16v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "IntLiteral.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block17v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block18v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block19v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block20v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block21v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block22v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block23v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block24v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMDLength, mojito_symbol: builtin.string "SIMDLength", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Comparable", "Equatable", "ImplicitlyCopyable", "Indexer", "TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.simd_length", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block25v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type mojito.index ]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block26v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMDLength.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block27v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block28v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block29v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block30v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block31v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block32v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block33v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMDLength.__ge__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMDLength.__gt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMDLength.__le__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMDLength.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block34v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block35v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMDLength.__mlir_index__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Span, mojito_symbol: builtin.string "Span", params: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Span", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "ImplicitlyCopyable", "__module$std$iter$Iterable", "Movable", "Sized", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.span", [[Bool(true)], [Bool(true)], [Conforms<Param(<"Span", 0, "T">), "Copyable">], [Bool(true)], [Bool(true)], [Bool(true)], [Conforms<Param(<"Span", 0, "T">), "Writable">]], [], [], false, [], [], [<"IteratorType", [Origin(<"Span.IteratorType", 0, "iterable_origin">)], lit.struct <"__module$std$span$_SpanIter" [Ty(kgen.param <Binder<<"Span", 0, "T"> ["AnyType"]; ; >>), Origin<Binder(<"Span", 2, "origin">) : lit.origin <Known(false)>>]>>], []>]: <() -> ()>
    {
      ^block36v1():
        lit.struct_field () [] [name: builtin.string "_data", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Span", 0, "T"> ["AnyType"]; ; >>), Origin<MutCast(Interior<Binder(<"Span", 2, "origin">) : lit.origin <Known(false)>, Known("element")> : lit.origin <Known(false)>) : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Span", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"Span", 0, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block37v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Span.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block38v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true), Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block39v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block40v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block41v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block42v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block43v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block44v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Span.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block45v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "Span.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block46v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Span.write_repr_to"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Span.write_to"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterable"]: <() -> ()>
        {
          ^block47v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "Span.__iter__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier VariadicList, mojito_symbol: builtin.string "VariadicList", params: builtin.type kgen.generator <[lit.trait <"AnyType">, lit.struct <"Bool" []>], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>, <"is_owned", PosOrKw, NotVararg, Absent>] {}>, [Type<"VariadicList", 0, Absent, Absent>, Value<"VariadicList", 1>]>, canonicalTrait: builtin.type lit.trait <"RegisterPassable", "Sized", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.variadics", [[Bool(true)], [Bool(true)], [Conforms<Param(<"VariadicList", 0, "T">), "Writable">]], [<"__deinit__", "VariadicList.__deinit__">, <"__moveinit__", "VariadicList.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block48v1():
        lit.struct_field () [] [name: builtin.string "_value", type: builtin.type lit.struct <"Span" [Ty(lit.struct <"Pointer" [Val(kgen.param_decl_ref <"VariadicList", 0, "elt_is_mutable"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"VariadicList", 0, "T"> ["AnyType"]; ; >>), Origin<Binder(<"VariadicList", 1, "origin">) : lit.origin <Expr(kgen.param_decl_ref <"VariadicList", 0, "elt_is_mutable"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"VariadicList", 0, "_EltPointerType"> : kgen.type >, value: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"VariadicList", 0, "elt_is_mutable"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"VariadicList", 0, "T"> ["AnyType"]; ; >>), Origin<Binder(<"VariadicList", 1, "origin">) : lit.origin <Expr(kgen.param_decl_ref <"VariadicList", 0, "elt_is_mutable"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"VariadicList", 1, "__unsafe_is_trivially_deinitable"> : lit.struct <"Bool" []>>, value: kgen.param_expr <xor, [kgen.param_decl_ref <"VariadicList", 1, "is_owned"> : lit.struct <"Bool" []>, mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]> : lit.struct <"Bool" []>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block49v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block50v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block51v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block52v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Bool(true), Trivial<Movable, Type(lit.struct <"Span" [Ty(lit.struct <"Pointer" [Val(kgen.param_decl_ref <"VariadicList", 0, "elt_is_mutable"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"VariadicList", 0, "T"> ["AnyType"]; ; >>), Origin<Binder(<"VariadicList", 1, "origin">) : lit.origin <Expr(kgen.param_decl_ref <"VariadicList", 0, "elt_is_mutable"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>]>)>>]>]: <() -> ()>
        {
          ^block53v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Eq<Expr(kgen.param_expr <xor, [kgen.param_decl_ref <"VariadicList", 1, "is_owned"> : lit.struct <"Bool" []>, mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]> : lit.struct <"Bool" []>), Value(Bool(true))>]>]: <() -> ()>
        {
          ^block54v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block55v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "VariadicList.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block56v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "VariadicList.write_repr_to"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "VariadicList.write_to"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_variadics__VariadicListIter, mojito_symbol: builtin.string "__module$std$builtin$variadics$_VariadicListIter", params: builtin.type kgen.generator <[lit.trait <"AnyType">, lit.struct <"Bool" []>], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>, <"is_owned", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$variadics$_VariadicListIter", 0, Absent, Absent>, Value<"__module$std$builtin$variadics$_VariadicListIter", 1>]>, canonicalTrait: builtin.type lit.trait <"RegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.variadics", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block57v1():
        lit.struct_field () [] [name: builtin.string "index", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "src", type: builtin.type lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"VariadicList" [Ty(kgen.param <Binder<<"__module$std$builtin$variadics$_VariadicListIter", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"__module$std$builtin$variadics$_VariadicListIter", 1, "is_owned"> : lit.struct <"Bool" []>)]>), Origin<Binder(<"__module$std$builtin$variadics$_VariadicListIter", 3, "origin">) : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$builtin$variadics$_VariadicListIter", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"__module$std$builtin$variadics$_VariadicListIter", 0, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$builtin$variadics$_VariadicListIter", 1, "variadic_list_type"> : kgen.type >, value: builtin.type lit.struct <"VariadicList" [Ty(kgen.param <Binder<<"__module$std$builtin$variadics$_VariadicListIter", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"__module$std$builtin$variadics$_VariadicListIter", 1, "is_owned"> : lit.struct <"Bool" []>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block58v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block59v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block60v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block61v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block62v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block63v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_StopIteration, mojito_symbol: builtin.string "__module$std$iter$StopIteration", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.iter", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block64v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block65v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block66v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block67v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block68v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block69v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block70v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block71v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier total, mojito_symbol: builtin.string "total", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"", PosOrKw, PosVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block72v1(r19_v0: lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>) !0:
        r20_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r20_v1) [] []: <(kgen.pointer <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, Known(0)>) -> ()>;
        pop.store (r19_v0, r20_v1) [] []: <(lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, kgen.pointer <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, Known(0)>) -> ()>;
        r21_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !2;
        r22_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.ref <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, Known(0)>)> !3;
        r23_v4 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$builtin$variadics$_VariadicListIter" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Local(277) : lit.origin <Known(false)>>, Origin<Local(277) : lit.origin <Known(false)>>]>, Known(0)>)> !4;
        r24_v5 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, Known(0)>)> !5;
        r25_v6 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, MutCast(AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(true)>, Known(0)>, Known(0)>)> !6;
        r27_v7 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>)> !7;
        r0_v8 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !8;
        r18_v9 = mojito.literal_materialize (r0_v8) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        r1_v10 = kgen.struct_create (r18_v9) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !10;
        pop.stack_alloc_lifetime_start (r21_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r1_v10, r21_v2) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r2_v11 = mojito.pointer_convert (r20_v1) [] []: <(kgen.pointer <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, Known(0)>) -> (lit.ref <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !11;
        pop.stack_alloc_lifetime_start (r22_v3) [] []: <(kgen.pointer <lit.ref <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> ()>;
        pop.store (r2_v11, r22_v3) [] []: <(lit.ref <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, kgen.pointer <lit.ref <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> ()>;
        r28_v12 = pop.load (r22_v3) [] []: <(kgen.pointer <lit.ref <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> (lit.ref <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !12;
        r29_v13 = lit.ref_to_pointer (r28_v12) [] []: <(lit.ref <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.pointer <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, Known(0)>)> !13;
        r4_v14 = mojito.pointer_convert (r29_v13) [] []: <(kgen.pointer <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, Known(0)>) -> (lit.ref <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, Untracked : lit.origin <Known(false)>, Known(0)>)> !14;
        r5_v15 = mojito.call_method (r4_v14) [] [mojito_method_call: mojito.method_call <"__iter__", Some("VariadicList.__iter__"), false, Absent, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(lit.ref <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, Untracked : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"__module$std$builtin$variadics$_VariadicListIter" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Local(277) : lit.origin <Known(false)>>, Origin<Local(277) : lit.origin <Known(false)>>]>)> !15;
        pop.stack_alloc_lifetime_end (r22_v3) [] []: <(kgen.pointer <lit.ref <lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> ()>;
        pop.stack_alloc_lifetime_start (r23_v4) [] []: <(kgen.pointer <lit.struct <"__module$std$builtin$variadics$_VariadicListIter" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Local(277) : lit.origin <Known(false)>>, Origin<Local(277) : lit.origin <Known(false)>>]>, Known(0)>) -> ()>;
        pop.store (r5_v15, r23_v4) [] []: <(lit.struct <"__module$std$builtin$variadics$_VariadicListIter" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Local(277) : lit.origin <Known(false)>>, Origin<Local(277) : lit.origin <Known(false)>>]>, kgen.pointer <lit.struct <"__module$std$builtin$variadics$_VariadicListIter" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Local(277) : lit.origin <Known(false)>>, Origin<Local(277) : lit.origin <Known(false)>>]>, Known(0)>) -> ()>;
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block73v1():
            r26_v17 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>)> !16;
            lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Some(26)]>]: <() -> ()>
            {
              ^block74v1():
                r7_v27 = mojito.pointer_convert (r23_v4) [] []: <(kgen.pointer <lit.struct <"__module$std$builtin$variadics$_VariadicListIter" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Local(277) : lit.origin <Known(false)>>, Origin<Local(277) : lit.origin <Known(false)>>]>, Known(0)>) -> (lit.ref <lit.struct <"__module$std$builtin$variadics$_VariadicListIter" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Local(277) : lit.origin <Known(false)>>, Origin<Local(277) : lit.origin <Known(false)>>]>, Untracked : lit.origin <Known(true)>, Known(0)>)> !17;
                pop.stack_alloc_lifetime_start (r27_v7) [] []: <(kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()>;
                r9_v28, r8_v29 = mojito.call_method (r7_v27, r27_v7) [] [mojito_method_call: mojito.method_call <"__next__", Some("__module$std$builtin$variadics$_VariadicListIter.__next__"), true, Absent, true, Some(Mut), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(lit.ref <lit.struct <"__module$std$builtin$variadics$_VariadicListIter" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Local(277) : lit.origin <Known(false)>>, Origin<Local(277) : lit.origin <Known(false)>>]>, Untracked : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> (lit.struct <"Bool" []>, lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, MutCast(AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(true)>, Known(0)>)> !18;
                hlcf.if (r9_v28) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block75v1():
                    r10_v30 = pop.load (r27_v7) [] []: <(kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> (lit.struct <"__module$std$iter$StopIteration" []>)> !19;
                    pop.stack_alloc_lifetime_end (r27_v7) [] []: <(kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()>;
                    pop.stack_alloc_lifetime_start (r26_v17) [] []: <(kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()>;
                    pop.store (r10_v30, r26_v17) [] []: <(lit.struct <"__module$std$iter$StopIteration" []>, kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()>;
                    pop.stack_alloc_lifetime_end (r26_v17) [] []: <(kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()>;
                    pop.stack_alloc_lifetime_end (r23_v4) [] []: <(kgen.pointer <lit.struct <"__module$std$builtin$variadics$_VariadicListIter" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Local(277) : lit.origin <Known(false)>>, Origin<Local(277) : lit.origin <Known(false)>>]>, Known(0)>) -> ()>;
                    lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
                }
                
                {
                  ^block76v1():
                    hlcf.yield () [] []: <() -> ()>
                };
                pop.stack_alloc_lifetime_start (r25_v6) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, MutCast(AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()>;
                pop.store (r8_v29, r25_v6) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, MutCast(AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, MutCast(AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()>;
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block77v1():
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block78v1():
                hlcf.unreachable () [] []: <() -> ()>
            }
            
            {
              ^block79v1():
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            };
            r30_v18 = pop.load (r25_v6) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, MutCast(AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, MutCast(AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(true)>, Known(0)>)> !20;
            r31_v19 = lit.ref_to_pointer (r30_v18) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, MutCast(AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !21;
            r11_v20 = mojito.pointer_convert (r31_v19) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !22;
            pop.stack_alloc_lifetime_start (r24_v5) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> ()>;
            pop.store (r11_v20, r24_v5) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> ()>;
            pop.stack_alloc_lifetime_end (r25_v6) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, MutCast(AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()>;
            r12_v21 = mojito.pointer_convert (r21_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked : lit.origin <Known(true)>, Known(0)>)> !23;
            r32_v22 = pop.load (r24_v5) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !24;
            r33_v23 = lit.ref_to_pointer (r32_v22) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !25;
            r14_v24 = mojito.pointer_convert (r33_v23) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !26;
            r13_v25 = pop.load (r14_v24) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !27;
            r16_v26 = mojito.call_method (r12_v21, r13_v25) [] [mojito_method_call: mojito.method_call <"__iadd__", Some("SIMD.__iadd__"), false, Absent, true, Some(Mut), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.none )> !28;
            pop.stack_alloc_lifetime_end (r24_v5) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, AnyIndex(AnyIndex(Field<Local(277) : lit.origin <Known(false)>, "src"> : lit.origin <Known(false)>) : lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, Known(0)>) -> ()>;
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        };
        r17_v16 = pop.load (r21_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !29;
        pop.stack_alloc_lifetime_end (r21_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        hlcf.return r17_v16
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier sum_three, mojito_symbol: builtin.string "sum_three", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>, <"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block80v1(r20_v31: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, r22_v32: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, r24_v33: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) !30:
        r21_v34 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !31;
        pop.stack_alloc_lifetime_start (r21_v34) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r20_v31, r21_v34) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r23_v35 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !32;
        pop.stack_alloc_lifetime_start (r23_v35) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r22_v32, r23_v35) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r25_v36 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !33;
        pop.stack_alloc_lifetime_start (r25_v36) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r24_v33, r25_v36) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r26_v37 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !34;
        r27_v38 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !35;
        r28_v39 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !36;
        r29_v40 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <pop.array <Known(3), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, Known(0)>)> !37;
        r30_v41 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <pop.array <Known(1), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, Known(0)>)> !38;
        r0_v42 = pop.load (r21_v34) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !39;
        r1_v43 = pop.load (r23_v35) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !40;
        r2_v44 = pop.load (r25_v36) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !41;
        pop.stack_alloc_lifetime_start (r26_v37) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r0_v42, r26_v37) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r6_v45 = mojito.pointer_convert (r26_v37) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !42;
        pop.stack_alloc_lifetime_start (r27_v38) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r1_v43, r27_v38) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r7_v46 = mojito.pointer_convert (r27_v38) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !43;
        pop.stack_alloc_lifetime_start (r28_v39) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r2_v44, r28_v39) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r8_v47 = mojito.pointer_convert (r28_v39) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !44;
        r9_v48 = pop.array_create (r6_v45, r7_v46, r8_v47) [] []: <(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>) -> (pop.array <Known(3), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>)> !45;
        pop.stack_alloc_lifetime_start (r29_v40) [] []: <(kgen.pointer <pop.array <Known(3), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, Known(0)>) -> ()>;
        pop.store (r9_v48, r29_v40) [] []: <(pop.array <Known(3), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, kgen.pointer <pop.array <Known(3), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, Known(0)>) -> ()>;
        r31_v49 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !46;
        r32_v50 = pop.array_gep (r29_v40, r31_v49) [] []: <(kgen.pointer <pop.array <Known(3), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.pointer <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>)> !47;
        r10_v51 = mojito.pointer_convert (r32_v50) [] []: <(kgen.pointer <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>) -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !48;
        r11_v52 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(3))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !49;
        r12_v53 = kgen.struct_create (r10_v51, r11_v52) [] []: <(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"Span" [Ty(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>]>)> !50;
        r13_v54 = kgen.struct_create (r12_v53) [] []: <(lit.struct <"Span" [Ty(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>]>) -> (lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>)> !51;
        r3_v55 = kgen.call (r13_v54) [] [callee: kgen.func_symbol <"total", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"", PosOrKw, PosVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Some(0), []>]: <(lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !52;
        pop.stack_alloc_lifetime_end (r29_v40) [] []: <(kgen.pointer <pop.array <Known(3), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, Known(0)>) -> ()>;
        r14_v56 = kgen.param_constant () [] [value: interp.uninitmem <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>]: <() -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !53;
        r15_v57 = pop.array_create (r14_v56) [] []: <(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>) -> (pop.array <Known(1), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>)> !54;
        pop.stack_alloc_lifetime_start (r30_v41) [] []: <(kgen.pointer <pop.array <Known(1), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, Known(0)>) -> ()>;
        pop.store (r15_v57, r30_v41) [] []: <(pop.array <Known(1), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, kgen.pointer <pop.array <Known(1), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, Known(0)>) -> ()>;
        r33_v58 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !55;
        r34_v59 = pop.array_gep (r30_v41, r33_v58) [] []: <(kgen.pointer <pop.array <Known(1), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.pointer <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>)> !56;
        r16_v60 = mojito.pointer_convert (r34_v59) [] []: <(kgen.pointer <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>) -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !57;
        r17_v61 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !58;
        r18_v62 = kgen.struct_create (r16_v60, r17_v61) [] []: <(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"Span" [Ty(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>]>)> !59;
        r19_v63 = kgen.struct_create (r18_v62) [] []: <(lit.struct <"Span" [Ty(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>]>) -> (lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>)> !60;
        r4_v64 = kgen.call (r19_v63) [] [callee: kgen.func_symbol <"total", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"", PosOrKw, PosVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Some(0), []>]: <(lit.struct <"VariadicList" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !61;
        pop.stack_alloc_lifetime_end (r30_v41) [] []: <(kgen.pointer <pop.array <Known(1), lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>>, Known(0)>) -> ()>;
        r5_v65 = mojito.call_method (r3_v55, r4_v64) [] [mojito_method_call: mojito.method_call <"__add__", Some("SIMD.__add__"), false, Absent, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !62;
        hlcf.return r5_v65
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier SIMD___add__, mojito_symbol: builtin.string "SIMD.__add__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <3: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier SIMD___iadd__, mojito_symbol: builtin.string "SIMD.__iadd__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier VariadicList___iter__, mojito_symbol: builtin.string "VariadicList.__iter__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.struct <"__module$std$builtin$variadics$_VariadicListIter" [Ty(kgen.param <Binder<<"VariadicList", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"VariadicList", 1, "is_owned"> : lit.struct <"Bool" []>), Origin<MutCast(Binder(<"VariadicList", 1, "origin">) : lit.origin <Expr(kgen.param_decl_ref <"VariadicList", 0, "elt_is_mutable"> : lit.struct <"Bool" []>)>) : lit.origin <Expr(kgen.param_decl_ref <"VariadicList", 1, "is_owned"> : lit.struct <"Bool" []>)>>, Origin<SelfRef : lit.origin <Expr(kgen.param_decl_ref <"VariadicList", 1, "is_owned"> : lit.struct <"Bool" []>)>>]>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (lit.struct <"__module$std$builtin$variadics$_VariadicListIter" [Ty(kgen.param <Binder<<"VariadicList", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"VariadicList", 1, "is_owned"> : lit.struct <"Bool" []>), Origin<MutCast(Binder(<"VariadicList", 1, "origin">) : lit.origin <Expr(kgen.param_decl_ref <"VariadicList", 0, "elt_is_mutable"> : lit.struct <"Bool" []>)>) : lit.origin <Expr(kgen.param_decl_ref <"VariadicList", 1, "is_owned"> : lit.struct <"Bool" []>)>>, Origin<SelfRef : lit.origin <Expr(kgen.param_decl_ref <"VariadicList", 1, "is_owned"> : lit.struct <"Bool" []>)>>]>)>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier __module_std_builtin_variadics__VariadicListIter___next__, mojito_symbol: builtin.string "__module$std$builtin$variadics$_VariadicListIter.__next__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"__module$std$iter$StopIteration" []>) -> (lit.ref <kgen.param <Binder<<"__module$std$builtin$variadics$_VariadicListIter", 0, "T"> ["AnyType"]; ; >>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>)>, <[Mut, ByrefError], <true, true>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <1: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"__module$std$iter$StopIteration" []>) -> (lit.ref <kgen.param <Binder<<"__module$std$builtin$variadics$_VariadicListIter", 0, "T"> ["AnyType"]; ; >>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>)>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r19]]
!1 = @[name: "xs", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r20]]
!2 = @[name: "s", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r21]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r22]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r23]]
!5 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r24]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r25]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r27]]
!8 = @[fused[?, fused<mojito.span <66, 67, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!9 = @[fused[?, fused<mojito.span <66, 67, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r18]]
!10 = @[fused[?, fused<mojito.span <66, 67, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!11 = @[fused[?, fused<mojito.span <81, 83, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r28]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r29]]
!14 = @[fused[?, fused<mojito.span <0, 0, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!15 = @[fused[?, fused<mojito.span <0, 0, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r26]]
!17 = @[fused[?, fused<mojito.span <0, 0, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!18 = @[fused[?, fused<mojito.span <0, 0, Absent>>["homogeneous_collector.mojo": line: 0, column: 0], fused<mojito.span <0, 0, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9, r8]]
!19 = @[fused[?, fused<mojito.span <0, 0, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!20 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r30]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r31]]
!22 = @[fused[?, fused<mojito.span <0, 0, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!23 = @[fused[?, fused<mojito.span <93, 94, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!24 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r32]]
!25 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r33]]
!26 = @[fused[?, fused<mojito.span <98, 99, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
!27 = @[fused[?, fused<mojito.span <98, 99, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
!28 = @[fused[?, fused<mojito.span <93, 94, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r16]]
!29 = @[fused[?, fused<mojito.span <111, 112, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!30 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r20, r22, r24]]
!31 = @[name: "a", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r21]]
!32 = @[name: "b", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r23]]
!33 = @[name: "c", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r25]]
!34 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r26]]
!35 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r27]]
!36 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r28]]
!37 = @[name: "__passed_varargs__", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r29]]
!38 = @[name: "__passed_varargs__", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r30]]
!39 = @[fused[?, fused<mojito.span <177, 178, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!40 = @[fused[?, fused<mojito.span <180, 181, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!41 = @[fused[?, fused<mojito.span <183, 184, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!42 = @[fused[?, fused<mojito.span <171, 185, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!43 = @[fused[?, fused<mojito.span <171, 185, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!44 = @[fused[?, fused<mojito.span <171, 185, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!45 = @[fused[?, fused<mojito.span <171, 185, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!46 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r31]]
!47 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r32]]
!48 = @[fused[?, fused<mojito.span <171, 185, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!49 = @[fused[?, fused<mojito.span <171, 185, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!50 = @[fused[?, fused<mojito.span <171, 185, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!51 = @[fused[?, fused<mojito.span <171, 185, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
!52 = @[fused[?, fused<mojito.span <171, 185, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!53 = @[fused[?, fused<mojito.span <188, 195, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
!54 = @[fused[?, fused<mojito.span <188, 195, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r15]]
!55 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r33]]
!56 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r34]]
!57 = @[fused[?, fused<mojito.span <188, 195, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r16]]
!58 = @[fused[?, fused<mojito.span <188, 195, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!59 = @[fused[?, fused<mojito.span <188, 195, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r18]]
!60 = @[fused[?, fused<mojito.span <188, 195, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r19]]
!61 = @[fused[?, fused<mojito.span <188, 195, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!62 = @[fused[?, fused<mojito.span <171, 195, Absent>>["homogeneous_collector.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
