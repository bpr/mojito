builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Boolable, mojito_symbol: builtin.string "Boolable", params: builtin.type kgen.generator <[lit.trait <"Boolable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Boolable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___bool___ov_, mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__bool__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block3v1(v0: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Comparable, mojito_symbol: builtin.string "Comparable", params: builtin.type kgen.generator <[lit.trait <"Comparable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Comparable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Equatable"]>]: <() -> ()>
    {
      ^block4v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___lt___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__lt__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block5v1(v1: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v2: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___gt___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__gt__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block6v1(v3: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v4: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___le___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__le__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block7v1(v5: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v6: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___ge___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__ge__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block8v1(v7: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v8: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Defaultable, mojito_symbol: builtin.string "Defaultable", params: builtin.type kgen.generator <[lit.trait <"Defaultable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Defaultable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block9v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___init___ov_, mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, sourceName: builtin.string "__init__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block10v1(v9: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Equatable, mojito_symbol: builtin.string "Equatable", params: builtin.type kgen.generator <[lit.trait <"Equatable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Equatable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block11v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___eq___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", Pos, NotVararg, Absent>, <"other", Pos, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__eq__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block12v1(v10: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v11: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___ne___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", Pos, NotVararg, Absent>, <"other", Pos, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__ne__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block13v1(v12: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v13: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Floatable, mojito_symbol: builtin.string "Floatable", params: builtin.type kgen.generator <[lit.trait <"Floatable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Floatable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block14v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___float___ov_, mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, sourceName: builtin.string "__float__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block15v1(v14: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Hashable, mojito_symbol: builtin.string "Hashable", params: builtin.type kgen.generator <[lit.trait <"Hashable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Hashable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block16v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___hash___ov_Some_u5B__u5F__u5F_module_u24_std_u24_hash_u24_hasher_u24_Hasher_u5D___u5F__u5F_module_u24_std_u24_hash_u24_hasher_u24_Hasher, mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"__module$std$hash$hasher$Hasher">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Hashable.__hash__", 0, "Some[__module$std$hash$hasher$Hasher]"> ["__module$std$hash$hasher$Hasher"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Mut], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"hasher", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[__module$std$hash$hasher$Hasher]", Inferred, NotVararg, Absent>] {}>, [Type<"Hashable.__hash__", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Hashable.__hash__", 0, "Some[__module$std$hash$hasher$Hasher]"> ["__module$std$hash$hasher$Hasher"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "__hash__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block17v1(v15: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v16: lit.ref <kgen.param <Binder<<"Hashable.__hash__", 0, "Some[__module$std$hash$hasher$Hasher]"> ["__module$std$hash$hasher$Hasher"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Indexer, mojito_symbol: builtin.string "Indexer", params: builtin.type kgen.generator <[lit.trait <"Indexer">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Indexer", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block18v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___mlir_index___ov_, mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (mojito.index )>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (mojito.index )>, sourceName: builtin.string "__mlir_index__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block19v1(v17: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Intable, mojito_symbol: builtin.string "Intable", params: builtin.type kgen.generator <[lit.trait <"Intable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Intable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block20v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___int___ov_, mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, sourceName: builtin.string "__int__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block21v1(v18: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier RegisterPassable, mojito_symbol: builtin.string "RegisterPassable", params: builtin.type kgen.generator <[lit.trait <"RegisterPassable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"RegisterPassable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Movable"]>]: <() -> ()>
    {
      ^block22v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Sized, mojito_symbol: builtin.string "Sized", params: builtin.type kgen.generator <[lit.trait <"Sized">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Sized", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block23v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___len___ov_SelfRead, mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, sourceName: builtin.string "__len__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block24v1(v19: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier TrivialRegisterPassable, mojito_symbol: builtin.string "TrivialRegisterPassable", params: builtin.type kgen.generator <[lit.trait <"TrivialRegisterPassable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"TrivialRegisterPassable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable", "ImplicitlyCopyable", "Movable", "RegisterPassable"]>]: <() -> ()>
    {
      ^block25v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Writable, mojito_symbol: builtin.string "Writable", params: builtin.type kgen.generator <[lit.trait <"Writable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Writable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block26v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_to_ov_Some_u5B_Writer_u5D__Writer, mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Writer">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Mut], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"writer", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[Writer]", Inferred, NotVararg, Absent>] {}>, [Type<"Writable.write_to", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "write_to", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block27v1(v20: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v21: lit.ref <kgen.param <Binder<<"Writable.write_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_repr_to_ov_Some_u5B_Writer_u5D__Writer, mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Writer">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_repr_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Mut], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"writer", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[Writer]", Inferred, NotVararg, Absent>] {}>, [Type<"Writable.write_repr_to", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_repr_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "write_repr_to", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block28v1(v22: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v23: lit.ref <kgen.param <Binder<<"Writable.write_repr_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Writer, mojito_symbol: builtin.string "Writer", params: builtin.type kgen.generator <[lit.trait <"Writer">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Writer", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block29v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_string_ov_StringSpan__u24_mut_u5F_string_Bool, mojito_symbol: builtin.string "__trait_dispatch.write_string$ov$StringSpan$$u24$mut$u5F$string$Bool", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"string", PosOrKw, NotVararg, Absent>] {}>>, <[<"$mut_string", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_string", Inferred, NotVararg, Absent>, <"$origin_string", Inferred, NotVararg, Absent>] {}>, [Value<"Writer.write_string", 0>, Origin<"Writer.write_string", 1, true, Absent>, Origin<"Writer.write_string", 2, false, Some(<"Writer.write_string", 1, "$_mlir_origin_$origin_string">)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "write_string", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block30v1(v24: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, v25: lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_ov__u2A_Ts_Writable_ctv0, mojito_symbol: builtin.string "__trait_dispatch.write$ov$$u2A$Ts$Writable$ctv0", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Writable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Writable"])>), Val(kgen.param_decl_ref <"Writer.write", 0, "Ts"> : kgen.param_list <lit.trait <"Writable">>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, kgen.param <Binder<<"Writer.write", 0, "*Ts"> ["Writable"]; ; >>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"", PosOrKw, PosVararg, Absent>] {}>>, <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Type<"Writer.write", 0, Absent, Absent>, Value<"Writer.write", 1>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, kgen.param <Binder<<"Writer.write", 0, "*Ts"> ["Writable"]; ; >>) -> (kgen.none )>, sourceName: builtin.string "write", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block31v1(v26: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, v27: kgen.param <Binder<<"Writer.write", 0, "*Ts"> ["Writable"]; ; >>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_enum_like_EnumLike, mojito_symbol: builtin.string "__module$std$builtin$enum$like$EnumLike", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$enum$like$EnumLike">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$enum$like$EnumLike", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["__module$std$builtin$enum$like$SumType"]>]: <() -> ()>
    {
      ^block32v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_enum_like_SumType, mojito_symbol: builtin.string "__module$std$builtin$enum$like$SumType", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$enum$like$SumType">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$enum$like$SumType", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block33v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__get_sum_discriminant_ov_, mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, sourceName: builtin.string "_get_sum_discriminant", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block34v1(v28: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_enum_like_UnionLike, mojito_symbol: builtin.string "__module$std$builtin$enum$like$UnionLike", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$enum$like$UnionLike">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$enum$like$UnionLike", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["__module$std$builtin$enum$like$SumType"]>]: <() -> ()>
    {
      ^block35v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__unsafe_get_union_payload_ov__ct_id, mojito_symbol: builtin.string "__trait_dispatch._unsafe_get_union_payload$ov$$ct$id", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.param <Expr(kgen.param_list_get <kgen.get_witness <kgen.type <kgen.param <SelfType>> : kgen.type , "__module$std$builtin$enum$like$UnionLike", "_union_case_types"> : kgen.param_list <lit.trait <"AnyType">>, kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 2, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : lit.trait <"AnyType">)>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>, <"id", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 0>, Origin<"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 1, true, Absent>, Value<"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 2>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.param <Expr(kgen.param_list_get <kgen.get_witness <kgen.type <kgen.param <SelfType>> : kgen.type , "__module$std$builtin$enum$like$UnionLike", "_union_case_types"> : kgen.param_list <lit.trait <"AnyType">>, kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 2, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : lit.trait <"AnyType">)>)>, sourceName: builtin.string "_unsafe_get_union_payload", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block36v1(v29: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_floatable_FloatableRaising, mojito_symbol: builtin.string "__module$std$builtin$floatable$FloatableRaising", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$floatable$FloatableRaising">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$floatable$FloatableRaising", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block37v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___float___ov_, mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, sourceName: builtin.string "__float__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block38v1(v30: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_int_IntableRaising, mojito_symbol: builtin.string "__module$std$builtin$int$IntableRaising", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$int$IntableRaising">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$int$IntableRaising", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block39v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___int___ov_, mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, sourceName: builtin.string "__int__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block40v1(v31: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_hash_hasher_Hasher, mojito_symbol: builtin.string "__module$std$hash$hasher$Hasher", params: builtin.type kgen.generator <[lit.trait <"__module$std$hash$hasher$Hasher">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$hash$hasher$Hasher", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block41v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___init___ov_, mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, sourceName: builtin.string "__init__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block42v1(v32: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__update_with_bytes_ov_Span__u24_mut_u5F_data_Bool_UInt8, mojito_symbol: builtin.string "__trait_dispatch._update_with_bytes$ov$Span$$u24$mut$u5F$data$Bool$UInt8", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>, Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"data", PosOrKw, NotVararg, Absent>] {}>>, <[<"$mut_data", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_data", Inferred, NotVararg, Absent>, <"$origin_data", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$hash$hasher$Hasher._update_with_bytes", 0>, Origin<"__module$std$hash$hasher$Hasher._update_with_bytes", 1, true, Absent>, Origin<"__module$std$hash$hasher$Hasher._update_with_bytes", 2, false, Some(<"__module$std$hash$hasher$Hasher._update_with_bytes", 1, "$_mlir_origin_$origin_data">)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>, Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, sourceName: builtin.string "_update_with_bytes", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block43v1(v33: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, v34: lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>, Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>]>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__update_with_simd_ov_SIMD__dtype_value___length_value_, mojito_symbol: builtin.string "__trait_dispatch._update_with_simd$ov$SIMD$$dtype$value$$$length$value$", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 0, "$dtype_value"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 1, "$length_value"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"value", PosOrKw, NotVararg, Absent>] {}>>, <[<"$dtype_value", Inferred, NotVararg, Absent>, <"$length_value", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$hash$hasher$Hasher._update_with_simd", 0>, Value<"__module$std$hash$hasher$Hasher._update_with_simd", 1>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 0, "$dtype_value"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 1, "$length_value"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, sourceName: builtin.string "_update_with_simd", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block44v1(v35: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, v36: lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 0, "$dtype_value"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 1, "$length_value"> : lit.struct <"SIMDLength" []>)]>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_update_ov_Some_u5B_Hashable_u5D__Hashable, mojito_symbol: builtin.string "__trait_dispatch.update$ov$Some$u5B$Hashable$u5D$$Hashable", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Hashable">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <Binder<<"__module$std$hash$hasher$Hasher.update", 0, "Some[Hashable]"> ["Hashable"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"value", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[Hashable]", Inferred, NotVararg, Absent>] {}>, [Type<"__module$std$hash$hasher$Hasher.update", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <Binder<<"__module$std$hash$hasher$Hasher.update", 0, "Some[Hashable]"> ["Hashable"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "update", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block45v1(v37: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, v38: lit.ref <kgen.param <Binder<<"__module$std$hash$hasher$Hasher.update", 0, "Some[Hashable]"> ["Hashable"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_finish_ov_, mojito_symbol: builtin.string "__trait_dispatch.finish$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, sourceName: builtin.string "finish", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block46v1(v39: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_Iterable, mojito_symbol: builtin.string "__module$std$iter$Iterable", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$Iterable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block47v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___iter___ov_SelfRef, mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorType" [Val(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>>]>>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$iter$Iterable.__iter__", 0>, Origin<"__module$std$iter$Iterable.__iter__", 1, true, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorType" [Val(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>>]>>)>, sourceName: builtin.string "__iter__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block48v1(v40: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_IterableOwned, mojito_symbol: builtin.string "__module$std$iter$IterableOwned", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$IterableOwned">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$IterableOwned", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block49v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___iter___ov_SelfVar, mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfVar", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorOwnedType" []>>)>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorOwnedType" []>>)>, sourceName: builtin.string "__iter__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block50v1(v41: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_Iterator, mojito_symbol: builtin.string "__module$std$iter$Iterator", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterator">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$Iterator", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable", "Movable"]>]: <() -> ()>
    {
      ^block51v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___next___ov_, mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, <[Mut], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, sourceName: builtin.string "__next__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block52v1(v42: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_bounds_ov_, mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>)]>)>, sourceName: builtin.string "bounds", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block53v1(v43: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_string_PathLike, mojito_symbol: builtin.string "__module$std$string$PathLike", params: builtin.type kgen.generator <[lit.trait <"__module$std$string$PathLike">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$string$PathLike", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block54v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___fspath___ov_, mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"__module$std$string$String" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"__module$std$string$String" []>)>, sourceName: builtin.string "__fspath__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block55v1(v44: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bool, mojito_symbol: builtin.string "Bool", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$enum$like$EnumLike", "Floatable", "Hashable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.bool", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block56v1():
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
          ^block57v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Bool.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block58v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block59v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block60v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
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
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block64v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Bool.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block65v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Bool.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Bool.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Bool.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Bool.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Bool.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Bool.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block66v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Bool.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Floatable"]: <() -> ()>
        {
          ^block67v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "Bool.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block68v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Bool.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block69v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "Bool.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block70v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$enum$like$EnumLike"]: <() -> ()>
        {
          ^block71v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", value: builtin.string "Bool._get_sum_discriminant"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier DType, mojito_symbol: builtin.string "DType", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Equatable", "Hashable", "ImplicitlyCopyable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.dtype", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block72v1():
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
          ^block73v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "DType.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block74v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block75v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block76v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block77v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block78v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block79v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block80v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "DType.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "DType.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block81v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "DType.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block82v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "DType.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "DType.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier IBox, mojito_symbol: builtin.string "IBox", params: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.none , <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"IBox", 0>]>, canonicalTrait: builtin.type lit.trait <"ImplicitlyCopyable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"lifecycle_member", [[Bool(true)]], [<"__copyinit__", "IBox.__copyinit__">], [], false, [], [], []>]: <() -> ()>
    {
      ^block83v1():
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block84v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "IBox.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block85v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block86v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block87v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block88v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block89v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block90v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier KBox, mojito_symbol: builtin.string "KBox", params: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.none , <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"KBox", 0>]>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"lifecycle_member", [[Bool(true)]], [<"__deinit__", "KBox.__deinit__">], [], false, [], [], []>]: <() -> ()>
    {
      ^block91v1():
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block92v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block93v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block94v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block95v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block96v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block97v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier MBox, mojito_symbol: builtin.string "MBox", params: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.none , <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"MBox", 0>]>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"lifecycle_member", [[Bool(true)]], [<"__moveinit__", "MBox.__moveinit__">], [], false, [], [], []>]: <() -> ()>
    {
      ^block98v1():
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block99v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block100v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block101v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block102v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block103v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block104v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Optional, mojito_symbol: builtin.string "Optional", params: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Optional", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Copyable", "Defaultable", "Deinitable", "__module$std$builtin$enum$like$UnionLike", "Equatable", "Hashable", "ImplicitlyCopyable", "__module$std$iter$Iterable", "__module$std$iter$IterableOwned", "Movable", "RegisterPassable", "Writable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "type 'Optional' does not conform to 'Deinitable' and must be explicitly destroyed", mojito_struct_decl: mojito.struct_decl <"std.collections.optional", [[Bool(true)], [Conforms<Param(<"Optional", 0, "T">), "Copyable">], [Bool(true)], [Conforms<Param(<"Optional", 0, "T">), "Deinitable">], [Bool(true)], [Conforms<Param(<"Optional", 0, "T">), "Equatable">], [Conforms<Param(<"Optional", 0, "T">), "Hashable">], [Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">], [Conforms<Param(<"Optional", 0, "T">), "Copyable">], [And<Conforms<Param(<"Optional", 0, "T">), "Movable">, Conforms<Param(<"Optional", 0, "T">), "Deinitable">>], [Conforms<Param(<"Optional", 0, "T">), "Movable">], [Conforms<Param(<"Optional", 0, "T">), "RegisterPassable">], [Conforms<Param(<"Optional", 0, "T">), "Writable">]], [<"__copyinit__", "Optional.__copyinit__">, <"__deinit__", "Optional.__deinit__">, <"__moveinit__", "Optional.__moveinit__">], [<"and_then", false>, <"deinit_assert_empty", false>, <"deinit_with", false>, <"map", false>, <"or_else", false>], false, [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"IteratorType", [Value(<"Optional.IteratorType", 0, "iterable_mut">), Origin(<"Optional.IteratorType", 1, "$_mlir_origin_iterable_origin">), Origin(<"Optional.IteratorType", 2, "iterable_origin">)], lit.struct <"__module$std$collections$optional$_OptionalIter" [Val(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Optional.IteratorType", 2, "iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Optional.IteratorType", 2, "iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>>]>>, <"_union_elt_type_for_case", [Value(<"Optional._union_elt_type_for_case", 0, "id">)], kgen.param <Expr(kgen.param_list_get <kgen.param_list <mojito.param <lit.trait <"AnyType"> | Constant(Type(lit.struct <"Tuple" []>))>, kgen.type <kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>> : lit.trait <"AnyType">> : kgen.param_list <lit.trait <"AnyType">>, kgen.param_decl_ref <"Optional._union_elt_type_for_case", 0, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : lit.trait <"AnyType">)>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_iterable_origin", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Optional.IteratorType", 0>, Origin<"Optional.IteratorType", 1, true, Absent>, Origin<"Optional.IteratorType", 2, false, Some(<"Optional.IteratorType", 1, "$_mlir_origin_iterable_origin">)>]>, kgen.type <lit.struct <"__module$std$collections$optional$_OptionalIter" [Val(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Optional.IteratorType", 2, "iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Optional.IteratorType", 2, "iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type >, <"_union_elt_type_for_case", kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.none , <[<"id", PosOrKw, NotVararg, Absent>] {}>, [Value<"Optional._union_elt_type_for_case", 0>]>, kgen.type <kgen.param <Expr(kgen.param_list_get <kgen.param_list <mojito.param <lit.trait <"AnyType"> | Constant(Type(lit.struct <"Tuple" []>))>, kgen.type <kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>> : lit.trait <"AnyType">> : kgen.param_list <lit.trait <"AnyType">>, kgen.param_decl_ref <"Optional._union_elt_type_for_case", 0, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : lit.trait <"AnyType">)>> : kgen.type >]>]: <() -> ()>
    {
      ^block105v1():
        lit.struct_field () [] [name: builtin.string "data", type: builtin.type lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>), Origin<lit.origin_union [] : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(0))>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_none", type: builtin.type lit.struct <"Tuple" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 1, "IteratorOwnedType"> : kgen.type >, value: builtin.type lit.struct <"__module$std$collections$optional$_OptionalOwnedIter" [Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 2, "_enum_is_exhaustive"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 3, "_sum_case_names"> : mojito.meta_tuple <(kgen.string , kgen.string )>>, value: mojito.param <mojito.meta_tuple <(kgen.string , kgen.string )> | Constant(Tuple[mojito.param <kgen.string  | Constant(KgenString("none"))>, mojito.param <kgen.string  | Constant(KgenString("some"))>])>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 4, "_union_case_types"> : kgen.param_list <lit.trait <"AnyType">>>, value: kgen.param_list <mojito.param <lit.trait <"AnyType"> | Constant(Type(lit.struct <"Tuple" []>))>, kgen.type <kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>> : lit.trait <"AnyType">> : kgen.param_list <lit.trait <"AnyType">>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "Copyable">, Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block106v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Optional.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block107v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "Copyable">, Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">, Conforms<Param(<"Optional", 0, "T">), "Movable">, Conforms<Param(<"Optional", 0, "T">), "RegisterPassable">]>]: <() -> ()>
        {
          ^block108v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "Deinitable">]>]: <() -> ()>
        {
          ^block109v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block110v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block111v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block112v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block113v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Optional.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block114v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Optional.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block115v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Optional.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Optional.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block116v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Optional.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block117v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Optional.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Optional.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$enum$like$UnionLike"]: <() -> ()>
        {
          ^block118v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", value: builtin.string "Optional._get_sum_discriminant"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._unsafe_get_union_payload$ov$$ct$id", value: builtin.string "Optional._unsafe_get_union_payload"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterable"]: <() -> ()>
        {
          ^block119v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "Optional.__iter__$ov$SelfRef"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$IterableOwned"]: <() -> ()>
        {
          ^block120v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfVar", value: builtin.string "Optional.__iter__$ov$SelfVar"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Origin, mojito_symbol: builtin.string "Origin", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"_mlir_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Origin", 0>, Origin<"Origin", 1, true, Absent>]>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.origin", [[Bool(true)]], [], [], false, [], [], [<"_get_element", kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.none , <[<"index", PosOrKw, NotVararg, Absent>] {}>, [Value<"Origin._get_element", 0>]>, lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>>, <"_get_owned_interior", kgen.generator <[kgen.string , lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>], kgen.none , <[<"$value_name", Inferred, NotVararg, Absent>, <"name", PosOrKw, NotVararg, Absent>] {}>, [Value<"Origin._get_owned_interior", 0>, Value<"Origin._get_owned_interior", 1>]>, lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>>]>]: <() -> ()>
    {
      ^block121v1():
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Origin", 0, "_subtree"> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>>, value: lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block122v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Origin.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block123v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block124v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block125v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block126v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block127v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block128v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier ParameterList, mojito_symbol: builtin.string "ParameterList", params: builtin.type kgen.generator <[lit.trait <"AnyType">, kgen.param_list <kgen.param <Binder<<"ParameterList", 0, "T"> ["AnyType"]; ; >>>], kgen.none , <[<"T", Inferred, NotVararg, Absent>, <"values", PosOrKw, NotVararg, Absent>] {}>, [Type<"ParameterList", 0, Absent, Absent>, Value<"ParameterList", 1>]>, canonicalTrait: builtin.type lit.trait <"Sized", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.variadics", [[Bool(true)], [Bool(true)], [Conforms<Param(<"ParameterList", 0, "T">), "Writable">]], [], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [<"empty_of", [Type(<"ParameterList.empty_of", 0, "T">)], lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.empty_of", 0, "T"> ["AnyType"]; ; >>), Val(mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>)]>>, <"of", [Type(<"ParameterList.of", 0, "T">), Type(<"ParameterList.of", 1, "*values">)], lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"ParameterList.of", 1, "values.values"> : kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>)]>>], [<"empty_of", kgen.generator <[lit.trait <"AnyType">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"ParameterList.empty_of", 0, Absent, Absent>]>, kgen.type <lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.empty_of", 0, "T"> ["AnyType"]; ; >>), Val(mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>)]>> : kgen.type >, <"of", kgen.generator <[lit.trait <"AnyType">, kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>, lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"ParameterList.of", 1, "values.values"> : kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>)]>], kgen.none , <[<"T", Inferred, NotVararg, Absent>, <"values.values", Inferred, NotVararg, Absent>, <"*values", PosOrKw, PosVararg, Absent>] {}>, [Type<"ParameterList.of", 0, Absent, Absent>, Value<"ParameterList.of", 1>, Value<"ParameterList.of", 2>]>, kgen.type <lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"ParameterList.of", 1, "values.values"> : kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>)]>> : kgen.type >]>]: <() -> ()>
    {
      ^block129v1():
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"ParameterList", 0, "_mlir_type"> : kgen.type >, value: builtin.type kgen.param_list <kgen.param <Binder<<"ParameterList", 0, "T"> ["AnyType"]; ; >>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"ParameterList", 1, "length"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>>, value: kgen.param_list_size <kgen.param_decl_ref <"ParameterList", 1, "values"> : kgen.param_list <kgen.param <Binder<<"ParameterList", 0, "T"> ["AnyType"]; ; >>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block130v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "ParameterList.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block131v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block132v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block133v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block134v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block135v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block136v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block137v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "ParameterList.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block138v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "ParameterList.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "ParameterList.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMDLength, mojito_symbol: builtin.string "SIMDLength", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Comparable", "Equatable", "ImplicitlyCopyable", "Indexer", "TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.simd_length", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>], [], []>]: <() -> ()>
    {
      ^block139v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type mojito.index ]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block140v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMDLength.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block141v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block142v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block143v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block144v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block145v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block146v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block147v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMDLength.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMDLength.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMDLength.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMDLength.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block148v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block149v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMDLength.__mlir_index__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Span, mojito_symbol: builtin.string "Span", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Span", 0>, Origin<"Span", 1, true, Absent>, Type<"Span", 2, Absent, Absent>, Origin<"Span", 3, false, Some(<"Span", 1, "$_mlir_origin_origin">)>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Equatable", "ImplicitlyCopyable", "__module$std$iter$Iterable", "Movable", "Sized", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.span", [[Bool(true)], [Conforms<Param(<"Span", 2, "T">), "Equatable">], [Bool(true)], [Conforms<Param(<"Span", 2, "T">), "Copyable">], [Bool(true)], [Bool(true)], [Bool(true)], [Conforms<Param(<"Span", 2, "T">), "Writable">]], [], [], false, [<"__ne__", 1>, <"write_to", 1>], [<"IteratorType", [Value(<"Span.IteratorType", 0, "iterable_mut">), Origin(<"Span.IteratorType", 1, "$_mlir_origin_iterable_origin">), Origin(<"Span.IteratorType", 2, "iterable_origin">)], lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Span", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Span", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>]>>, <"_OriginCastType", [Value(<"Span._OriginCastType", 0, "$_mlir_origin_target_origin">), Value(<"Span._OriginCastType", 1, "target_origin">)], lit.struct <"Span" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Span.IteratorType", 1, "$_mlir_origin_iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Span.IteratorType", 1, "$_mlir_origin_iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>]>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_iterable_origin", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Span.IteratorType", 0>, Origin<"Span.IteratorType", 1, true, Absent>, Origin<"Span.IteratorType", 2, false, Some(<"Span.IteratorType", 1, "$_mlir_origin_iterable_origin">)>]>, kgen.type <lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Span", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Span", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type >, <"_OriginCastType", kgen.generator <[lit.origin <Expr(kgen.param_decl_ref <"$unbound:mut", 0, "mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"$_mlir_origin_target_origin", Inferred, NotVararg, Absent>, <"target_origin", PosOrKw, NotVararg, Absent>] {}>, [Origin<"Span._OriginCastType", 0, true, Absent>, Origin<"Span._OriginCastType", 1, false, Some(<"Span._OriginCastType", 0, "$_mlir_origin_target_origin">)>]>, kgen.type <lit.struct <"Span" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Span.IteratorType", 1, "$_mlir_origin_iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Span.IteratorType", 1, "$_mlir_origin_iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type >]>]: <() -> ()>
    {
      ^block150v1():
        lit.struct_field () [] [name: builtin.string "_data", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<lit.interior_origin <kgen.param_decl_ref <"Span", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>, Known("element")> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(0))>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Span", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block151v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Span.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block152v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true), Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block153v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block154v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block155v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block156v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block157v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block158v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Span.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block159v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Span.__eq__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Span.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block160v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "Span.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block161v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Span.write_repr_to"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Span.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterable"]: <() -> ()>
        {
          ^block162v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "Span.__iter__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier StringLiteral, mojito_symbol: builtin.string "StringLiteral", params: builtin.type kgen.generator <[kgen.string ], kgen.none , <[<"value", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringLiteral", 0>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Defaultable", "__module$std$builtin$floatable$FloatableRaising", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.string_literal", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [<"_from", [Type(<"StringLiteral._from", 0, "s">)], lit.struct <"StringLiteral" [Val(kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(mojito.meta_tuple <()>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, lit.struct <"ParameterList" []>) -> (kgen.string )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$collections$string$string$span$_get_kgen_string" []>)>, mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>, kgen.param_decl_ref <"StringLiteral._from", 0, "s"> : lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, mojito.param <lit.struct <"ParameterList" []> | Constant(Struct<"ParameterList" []>)>]> : kgen.string )]>>], [<"_from", kgen.generator <[lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>], kgen.none , <[<"s", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringLiteral._from", 0>]>, kgen.type <lit.struct <"StringLiteral" [Val(kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(mojito.meta_tuple <()>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, lit.struct <"ParameterList" []>) -> (kgen.string )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$collections$string$string$span$_get_kgen_string" []>)>, mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>, kgen.param_decl_ref <"StringLiteral._from", 0, "s"> : lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, mojito.param <lit.struct <"ParameterList" []> | Constant(Struct<"ParameterList" []>)>]> : kgen.string )]>> : kgen.type >]>]: <() -> ()>
    {
      ^block163v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block164v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "StringLiteral.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block165v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block166v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block167v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block168v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block169v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block170v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block171v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "StringLiteral.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block172v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "StringLiteral.__init__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block173v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringLiteral.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringLiteral.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block174v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "StringLiteral.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block175v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "StringLiteral.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block176v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "StringLiteral.__fspath__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier StringSpan, mojito_symbol: builtin.string "StringSpan", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringSpan", 0>, Origin<"StringSpan", 1, true, Absent>, Origin<"StringSpan", 2, false, Some(<"StringSpan", 1, "$_mlir_origin_origin">)>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Defaultable", "Equatable", "__module$std$builtin$floatable$FloatableRaising", "Hashable", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "Writable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.string", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block177v1():
        lit.struct_field () [] [name: builtin.string "_data", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Origin<lit.interior_origin <kgen.param_decl_ref <"StringSpan", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(0))>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"StringSpan", 0, "Immutable"> : kgen.type >, value: builtin.type lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"StringSpan", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"StringSpan", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block178v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "StringSpan.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block179v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block180v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block181v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block182v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block183v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block184v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block185v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "StringSpan.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block186v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "StringSpan.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block187v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "StringSpan.__eq__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "StringSpan.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block188v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "StringSpan.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block189v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringSpan.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringSpan.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block190v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "StringSpan.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block191v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "StringSpan.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block192v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "StringSpan.__fspath__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Tuple, mojito_symbol: builtin.string "Tuple", params: builtin.type kgen.generator <[lit.trait <"Movable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>), Val(kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>)]>], kgen.none , <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Type<"Tuple", 0, Absent, Absent>, Value<"Tuple", 1>]>, canonicalTrait: builtin.type lit.trait <"Comparable", "Copyable", "Defaultable", "Equatable", "Hashable", "ImplicitlyCopyable", "Deinitable", "Movable", "RegisterPassable", "Sized", "Writable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "Use `deinit_with()` to explicitly destroy a `Tuple` with non-`Deinitable` elements", mojito_struct_decl: mojito.struct_decl <"std.builtin.tuple", [[And<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Comparable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Equatable">>], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Defaultable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Equatable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Hashable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">], [Bool(true)], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">], [Bool(true)], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Writable">]], [<"__copyinit__", "Tuple.__copyinit__">, <"__deinit__", "Tuple.__deinit__">, <"__moveinit__", "Tuple.__moveinit__">], [<"concat", false>, <"consume_elements", false>, <"deinit_with", false>, <"reverse", false>], true, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block193v1():
        lit.struct_field () [] [name: builtin.string "storage", type: builtin.type kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 0, "__unsafe_is_trivially_copyable"> : lit.struct <"Bool" []>>, value: mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Copyable), true>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 1, "__unsafe_is_trivially_deinitable"> : lit.struct <"Bool" []>>, value: mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Deinitable), true>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 2, "__unsafe_is_trivially_movable"> : lit.struct <"Bool" []>>, value: mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Movable), true>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block194v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Tuple.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block195v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">, Bool(true), Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">]>]: <() -> ()>
        {
          ^block196v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">]>]: <() -> ()>
        {
          ^block197v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[And<Or<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">>, Eq<Expr(mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Copyable), true>), Value(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>)>>]>]: <() -> ()>
        {
          ^block198v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Or<Or<Or<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">>, Bool(true)>, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">>, Eq<Expr(mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Movable), true>), Value(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>)>>]>]: <() -> ()>
        {
          ^block199v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">, Eq<Expr(mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Deinitable), true>), Value(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>)>>]>]: <() -> ()>
        {
          ^block200v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block201v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Tuple.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Tuple.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Tuple.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Tuple.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Tuple.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Tuple.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block202v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Tuple.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block203v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Tuple.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Tuple.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block204v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Tuple.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block205v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "Tuple.__len__$ov$SelfRead"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block206v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Tuple.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Tuple.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier TypeList, mojito_symbol: builtin.string "TypeList", params: builtin.type kgen.generator <[lit.meta <lit.trait <"AnyType">>, kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>], kgen.none , <[<"Trait", Inferred, NotVararg, Absent>, <"values", PosOrKw, NotVararg, Absent>] {}>, [Value<"TypeList", 0>, Value<"TypeList", 1>]>, canonicalTrait: builtin.type lit.trait <"Sized", "TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.variadics", [[Bool(true)], [Bool(true)]], [], [], false, [], [<"__getitem_param__", [Type(<"TypeList.__getitem_param__", 0, "idx">)], kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, lit.struct <["_mlir_value": kgen.cast_from_builtin <lit.struct_extract <kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value"> : mojito.index > : kgen.simd <Known(1), Known(int)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.cast_from_builtin <lit.struct_extract <kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value"> : mojito.index > : kgen.simd <Known(1), Known(int)>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>)>>, <"_get_type_at_index", [Value(<"TypeList._get_type_at_index", 0, "idx">)], kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, lit.struct <["_mlir_value": kgen.cast_from_builtin <kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index > : kgen.simd <Known(1), Known(int)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.cast_from_builtin <kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index > : kgen.simd <Known(1), Known(int)>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>)>>, <"of", [Value(<"TypeList.of", 0, "Trait">), Type(<"TypeList.of", 1, "*Ts">)], lit.struct <"TypeList" [Val(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>), Val(kgen.param_decl_ref <"TypeList.of", 1, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>)]>>], [<"__getitem_param__", kgen.generator <[lit.struct <"SIMDLength" []>], kgen.none , <[<"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"TypeList.__getitem_param__", 0>]>, kgen.type <kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, lit.struct <["_mlir_value": kgen.cast_from_builtin <lit.struct_extract <kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value"> : mojito.index > : kgen.simd <Known(1), Known(int)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.cast_from_builtin <lit.struct_extract <kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value"> : mojito.index > : kgen.simd <Known(1), Known(int)>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>)>> : kgen.type >, <"_get_type_at_index", kgen.generator <[mojito.index ], kgen.none , <[<"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"TypeList._get_type_at_index", 0>]>, kgen.type <kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, lit.struct <["_mlir_value": kgen.cast_from_builtin <kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index > : kgen.simd <Known(1), Known(int)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.cast_from_builtin <kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index > : kgen.simd <Known(1), Known(int)>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>)>> : kgen.type >, <"of", kgen.generator <[lit.meta <lit.trait <"AnyType">>, lit.trait <"AnyType">, lit.struct <"TypeList" [Val(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>), Val(kgen.param_decl_ref <"TypeList.of", 1, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>)]>], kgen.none , <[<"Trait", Inferred, NotVararg, Absent>, <"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Value<"TypeList.of", 0>, Type<"TypeList.of", 1, Some(<"TypeList.of", 0, "Trait">), Absent>, Value<"TypeList.of", 2>]>, kgen.type <lit.struct <"TypeList" [Val(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>), Val(kgen.param_decl_ref <"TypeList.of", 1, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>)]>> : kgen.type >]>]: <() -> ()>
    {
      ^block207v1():
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"TypeList", 0, "_mlir_type"> : kgen.type >, value: builtin.type kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"TypeList", 1, "_raw_length"> : mojito.index >, value: kgen.cast_to_builtin <lit.struct_extract <kgen.param_list_size <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>>, "_mlir_value"> : kgen.simd <Known(1), Known(int)>> : mojito.index ]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"TypeList", 2, "length"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>>, value: kgen.param_list_size <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block208v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "TypeList.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block209v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block210v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block211v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block212v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block213v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block214v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block215v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "TypeList.__len__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier VariadicPack, mojito_symbol: builtin.string "VariadicPack", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"VariadicPack", 0, "elt_is_mutable"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"VariadicPack", 0, "elt_is_mutable"> : lit.struct <"Bool" []>)>, lit.meta <lit.trait <"AnyType">>, lit.trait <"AnyType">, lit.struct <"Bool" []>, lit.struct <"TypeList" [Val(kgen.param_decl_ref <"VariadicPack", 3, "element_trait"> : lit.meta <lit.trait <"AnyType">>), Val(kgen.param_decl_ref <"VariadicPack", 4, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"VariadicPack", 3, "element_trait"> : lit.meta <lit.trait <"AnyType">>)>>)]>], kgen.none , <[<"elt_is_mutable", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", Inferred, NotVararg, Absent>, <"element_trait", Inferred, NotVararg, Absent>, <"Ts.values", Inferred, PackVararg, Absent>, <"is_owned", PosOrKw, NotVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Value<"VariadicPack", 0>, Origin<"VariadicPack", 1, true, Absent>, Origin<"VariadicPack", 2, false, Some(<"VariadicPack", 1, "$_mlir_origin_origin">)>, Value<"VariadicPack", 3>, Type<"VariadicPack", 4, Some(<"VariadicPack", 3, "element_trait">), Absent>, Value<"VariadicPack", 5>, Value<"VariadicPack", 6>]>, canonicalTrait: builtin.type lit.trait <"Copyable", "RegisterPassable", "Sized", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.variadics", [[Not(Eq<Expr(kgen.param_decl_ref <"VariadicPack", 5, "is_owned"> : lit.struct <"Bool" []>), Value(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>)>)], [Bool(true)], [Bool(true)], [Conforms<Values[Param(<"VariadicPack", 4, "Ts">)], "Writable">]], [<"__copyinit__", "VariadicPack.__copyinit__">, <"__deinit__", "VariadicPack.__deinit__">, <"__moveinit__", "VariadicPack.__moveinit__">], [<"consume_elements", false>], false, [<"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block216v1():
        lit.struct_field () [] [name: builtin.string "_value", type: builtin.type lit.ref_pack <[kgen.param <Binder<<"VariadicPack", 4, "*Ts"> ["AnyType"]; ; <"VariadicPack", 3, "element_trait">>>], kgen.param_decl_ref <"VariadicPack", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"VariadicPack", 0, "elt_is_mutable"> : lit.struct <"Bool" []>)>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"VariadicPack", 0, "_kgen_pack_with_pointer_type"> : kgen.type >, value: builtin.type kgen.struct <(kgen.param <Expr(kgen.param_list_tabulate <kgen.param_list_size <kgen.param_decl_ref <"VariadicPack", 4, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"VariadicPack", 3, "element_trait"> : lit.meta <lit.trait <"AnyType">>)>>>, kgen.type <kgen.pointer <kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"VariadicPack", 4, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"VariadicPack", 3, "element_trait"> : lit.meta <lit.trait <"AnyType">>)>>, kgen.param_index_ref <0, 0> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : kgen.param <Expr(kgen.param_decl_ref <"VariadicPack", 3, "element_trait"> : lit.meta <lit.trait <"AnyType">>)>)>, Known(0)>> : kgen.type > : kgen.param_list <kgen.type >)>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"VariadicPack", 1, "_loaded_kgen_pack_type"> : kgen.type >, value: builtin.type kgen.struct <(kgen.param <Binder<<"VariadicPack", 4, "*Ts"> ["AnyType"]; ; <"VariadicPack", 3, "element_trait">>>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"VariadicPack", 2, "_mlir_type"> : kgen.type >, value: builtin.type lit.ref_pack <[kgen.param <Binder<<"VariadicPack", 4, "*Ts"> ["AnyType"]; ; <"VariadicPack", 3, "element_trait">>>], kgen.param_decl_ref <"VariadicPack", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"VariadicPack", 0, "elt_is_mutable"> : lit.struct <"Bool" []>)>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"VariadicPack", 3, "__unsafe_is_trivially_deinitable"> : lit.struct <"Bool" []>>, value: kgen.param_expr <xor, [kgen.param_decl_ref <"VariadicPack", 5, "is_owned"> : lit.struct <"Bool" []>, mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]> : lit.struct <"Bool" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"VariadicPack", 4, "_kgen_element_types"> : kgen.param_list <kgen.type >>, value: kgen.param_expr <rebind, [kgen.param_decl_ref <"VariadicPack", 4, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"VariadicPack", 3, "element_trait"> : lit.meta <lit.trait <"AnyType">>)>>]> : kgen.param_list <kgen.type >]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"VariadicPack", 5, "_variadic_pointer_types"> : kgen.param_list <kgen.type >>, value: kgen.param_list_tabulate <kgen.param_list_size <kgen.param_decl_ref <"VariadicPack", 4, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"VariadicPack", 3, "element_trait"> : lit.meta <lit.trait <"AnyType">>)>>>, kgen.type <kgen.pointer <kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"VariadicPack", 4, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"VariadicPack", 3, "element_trait"> : lit.meta <lit.trait <"AnyType">>)>>, kgen.param_index_ref <0, 0> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>> : kgen.param <Expr(kgen.param_decl_ref <"VariadicPack", 3, "element_trait"> : lit.meta <lit.trait <"AnyType">>)>)>, Known(0)>> : kgen.type > : kgen.param_list <kgen.type >]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"VariadicPack", 6, "_variadic_with_pointers_removed"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"VariadicPack", 3, "element_trait"> : lit.meta <lit.trait <"AnyType">>)>>>, value: kgen.param_decl_ref <"VariadicPack", 4, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"VariadicPack", 3, "element_trait"> : lit.meta <lit.trait <"AnyType">>)>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Not(Eq<Expr(kgen.param_decl_ref <"VariadicPack", 5, "is_owned"> : lit.struct <"Bool" []>), Value(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>)>)]>]: <() -> ()>
        {
          ^block217v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "VariadicPack.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block218v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block219v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block220v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block221v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Bool(true), Trivial<Movable, Type(lit.ref_pack <[kgen.param <Binder<<"VariadicPack", 4, "*Ts"> ["AnyType"]; ; <"VariadicPack", 3, "element_trait">>>], kgen.param_decl_ref <"VariadicPack", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"VariadicPack", 0, "elt_is_mutable"> : lit.struct <"Bool" []>)>>)>>]>]: <() -> ()>
        {
          ^block222v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Eq<Expr(kgen.param_expr <xor, [kgen.param_decl_ref <"VariadicPack", 5, "is_owned"> : lit.struct <"Bool" []>, mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]> : lit.struct <"Bool" []>), Value(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>)>]>]: <() -> ()>
        {
          ^block223v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block224v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "VariadicPack.__len__$ov$SelfRead"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block225v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "VariadicPack.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "VariadicPack.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_collections_optional__OptionalIter, mojito_symbol: builtin.string "__module$std$collections$optional$_OptionalIter", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 0, "mut"> : lit.struct <"Bool" []>)>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$collections$optional$_OptionalIter", 0>, Origin<"__module$std$collections$optional$_OptionalIter", 1, true, Absent>, Type<"__module$std$collections$optional$_OptionalIter", 2, Absent, Absent>, Origin<"__module$std$collections$optional$_OptionalIter", 3, false, Some(<"__module$std$collections$optional$_OptionalIter", 1, "$_mlir_origin_origin">)>]>, canonicalTrait: builtin.type lit.trait <"__module$std$iter$Iterator">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.collections.optional", [[Conforms<Param(<"__module$std$collections$optional$_OptionalIter", 2, "T">), "Copyable">]], [], [], false, [<"bounds", 0>], [], []>]: <() -> ()>
    {
      ^block226v1():
        lit.struct_field () [] [name: builtin.string "src", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 0, "mut"> : lit.struct <"Bool" []>), Ty(lit.struct <"Optional" [Ty(kgen.param <Binder<<"__module$std$collections$optional$_OptionalIter", 2, "T"> ["AnyType"]; ; >>)]>), Origin<kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(0))>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "index", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$collections$optional$_OptionalIter", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"__module$std$collections$optional$_OptionalIter", 2, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block227v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block228v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block229v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block230v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block231v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block232v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block233v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "__module$std$collections$optional$_OptionalIter.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "__module$std$collections$optional$_OptionalIter.bounds$ov$"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_collections_optional__OptionalOwnedIter, mojito_symbol: builtin.string "__module$std$collections$optional$_OptionalOwnedIter", params: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$collections$optional$_OptionalOwnedIter", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Deinitable", "__module$std$iter$Iterator", "Movable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "type '_OptionalOwnedIter' does not conform to 'Deinitable' and must be explicitly destroyed", mojito_struct_decl: mojito.struct_decl <"std.collections.optional", [[Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Deinitable">], [Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">], [Bool(true)]], [<"__deinit__", "__module$std$collections$optional$_OptionalOwnedIter.__deinit__">, <"__moveinit__", "__module$std$collections$optional$_OptionalOwnedIter.__moveinit__">], [], false, [<"bounds", 0>], [], []>]: <() -> ()>
    {
      ^block234v1():
        lit.struct_field () [] [name: builtin.string "data", type: builtin.type lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Binder<<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T"> ["AnyType"]; ; >>), Origin<lit.origin_union [] : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(0))>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "index", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$collections$optional$_OptionalOwnedIter", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block235v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block236v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">, Bool(true)]>]: <() -> ()>
        {
          ^block237v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Deinitable">, Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">]>]: <() -> ()>
        {
          ^block238v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Or<Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">, Bool(true)>]>]: <() -> ()>
        {
          ^block239v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block240v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block241v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "__module$std$collections$optional$_OptionalOwnedIter.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "__module$std$collections$optional$_OptionalOwnedIter.bounds$ov$"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_io_file_descriptor_BorrowedFileDescriptor, mojito_symbol: builtin.string "__module$std$io$file$descriptor$BorrowedFileDescriptor", params: builtin.type kgen.generator <[lit.origin <Known(false)>, lit.origin <Known(false)>], kgen.none , <[<"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Origin<"__module$std$io$file$descriptor$BorrowedFileDescriptor", 0, true, Absent>, Origin<"__module$std$io$file$descriptor$BorrowedFileDescriptor", 1, false, Some(<"__module$std$io$file$descriptor$BorrowedFileDescriptor", 0, "$_mlir_origin_origin">)>]>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable", "Writer">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.io.file_descriptor", [[Bool(true)], [Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block242v1():
        lit.struct_field () [] [name: builtin.string "_value", type: builtin.type lit.struct <"__module$std$io$file$descriptor$RawFileDescriptor" []>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block243v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "__module$std$io$file$descriptor$BorrowedFileDescriptor.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block244v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block245v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block246v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block247v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block248v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block249v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writer"]: <() -> ()>
        {
          ^block250v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write$ov$$u2A$Ts$Writable$ctv0", value: builtin.string "__module$std$io$file$descriptor$BorrowedFileDescriptor.write"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_string$ov$StringSpan$$u24$mut$u5F$string$Bool", value: builtin.string "__module$std$io$file$descriptor$BorrowedFileDescriptor.write_string"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_io_file_descriptor_RawFileDescriptor, mojito_symbol: builtin.string "__module$std$io$file$descriptor$RawFileDescriptor", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable", "Writer">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.io.file_descriptor", [[Bool(true)], [Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block251v1():
        lit.struct_field () [] [name: builtin.string "_value", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int32))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block252v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "__module$std$io$file$descriptor$RawFileDescriptor.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block253v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block254v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block255v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block256v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block257v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block258v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writer"]: <() -> ()>
        {
          ^block259v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write$ov$$u2A$Ts$Writable$ctv0", value: builtin.string "__module$std$io$file$descriptor$RawFileDescriptor.write"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_string$ov$StringSpan$$u24$mut$u5F$string$Bool", value: builtin.string "__module$std$io$file$descriptor$RawFileDescriptor.write_string"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_span__SpanIter, mojito_symbol: builtin.string "__module$std$span$_SpanIter", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$span$_SpanIter", 0>, Origin<"__module$std$span$_SpanIter", 1, true, Absent>, Type<"__module$std$span$_SpanIter", 2, Absent, Absent>, Origin<"__module$std$span$_SpanIter", 3, false, Some(<"__module$std$span$_SpanIter", 1, "$_mlir_origin_origin">)>]>, canonicalTrait: builtin.type lit.trait <"Copyable", "__module$std$iter$Iterator", "Sized">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.span", [[Bool(true)], [Conforms<Param(<"__module$std$span$_SpanIter", 2, "T">), "Copyable">], [Bool(true)]], [<"__copyinit__", "__module$std$span$_SpanIter.__copyinit__">, <"__deinit__", "__module$std$span$_SpanIter.__deinit__">, <"__moveinit__", "__module$std$span$_SpanIter.__moveinit__">], [], false, [<"bounds", 0>], [<"IteratorType", [Value(<"__module$std$span$_SpanIter.IteratorType", 0, "iterable_mut">), Origin(<"__module$std$span$_SpanIter.IteratorType", 1, "$_mlir_origin_iterable_origin">), Origin(<"__module$std$span$_SpanIter.IteratorType", 2, "iterable_origin">)], lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_iterable_origin", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$span$_SpanIter.IteratorType", 0>, Origin<"__module$std$span$_SpanIter.IteratorType", 1, true, Absent>, Origin<"__module$std$span$_SpanIter.IteratorType", 2, false, Some(<"__module$std$span$_SpanIter.IteratorType", 1, "$_mlir_origin_iterable_origin">)>]>, kgen.type <lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type >]>]: <() -> ()>
    {
      ^block260v1():
        lit.struct_field () [] [name: builtin.string "src", type: builtin.type lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "index", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$span$_SpanIter", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block261v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "__module$std$span$_SpanIter.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block262v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block263v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block264v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[And<Bool(true), Trivial<Copyable, Type(lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>>]>]: <() -> ()>
        {
          ^block265v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Bool(true), Trivial<Movable, Type(lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>>]>]: <() -> ()>
        {
          ^block266v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Bool(true), Trivial<Deinitable, Type(lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>>]>]: <() -> ()>
        {
          ^block267v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block268v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "__module$std$span$_SpanIter.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block269v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "__module$std$span$_SpanIter.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "__module$std$span$_SpanIter.bounds$ov$"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_string_String, mojito_symbol: builtin.string "__module$std$string$String", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$floatable$FloatableRaising", "Hashable", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "Writable", "Writer">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.string", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [<"__copyinit__", "__module$std$string$String.__copyinit__">, <"__deinit__", "__module$std$string$String.__deinit__">, <"__moveinit__", "__module$std$string$String.__moveinit__">], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>, <"write", 1>], [], [<"_InteriorOrigin", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>], kgen.none , <[<"$mut_origin", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$string$String._InteriorOrigin", 0>, Origin<"__module$std$string$String._InteriorOrigin", 1, true, Absent>, Origin<"__module$std$string$String._InteriorOrigin", 2, false, Some(<"__module$std$string$String._InteriorOrigin", 1, "$_mlir_origin_origin">)>]>, lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 1, "$_mlir_origin_origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>>]>]: <() -> ()>
    {
      ^block270v1():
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
          ^block271v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "__module$std$string$String.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block272v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block273v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block274v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block275v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block276v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block277v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block278v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "__module$std$string$String.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block279v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "__module$std$string$String.__eq__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "__module$std$string$String.__ge__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "__module$std$string$String.__gt__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "__module$std$string$String.__le__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "__module$std$string$String.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "__module$std$string$String.__ne__$ov$String"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block280v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "__module$std$string$String.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block281v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "__module$std$string$String.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block282v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$string$String.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$string$String.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writer"]: <() -> ()>
        {
          ^block283v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write$ov$$u2A$Ts$Writable$ctv0", value: builtin.string "__module$std$string$String.write$ov$$u2A$Ts$Writable$ctv0"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_string$ov$StringSpan$$u24$mut$u5F$string$Bool", value: builtin.string "__module$std$string$String.write_string"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block284v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "__module$std$string$String.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block285v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "__module$std$string$String.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block286v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "__module$std$string$String.__fspath__"]: <() -> ()>
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier IBox___copyinit__, mojito_symbol: builtin.string "IBox.__copyinit__", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(lit.ref <lit.struct <"IBox" [Val(kgen.param_decl_ref <"IBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"IBox" [Val(kgen.param_decl_ref <"IBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <1, Default>>, <[<"copy", Kw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"IBox", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"IBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>, kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"IBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block287v1(r2_v45: kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"IBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>, r3_v46: kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"IBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) !0:
        r4_v47 = kgen.struct_gep (r2_v45) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"IBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !1;
        r0_v48 = pop.load (r4_v47) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !2;
        r5_v49 = kgen.struct_gep (r3_v46) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"IBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !3;
        pop.store (r0_v48, r5_v49) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !4;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier MBox___moveinit__, mojito_symbol: builtin.string "MBox.__moveinit__", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(lit.ref <lit.struct <"MBox" [Val(kgen.param_decl_ref <"MBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"MBox" [Val(kgen.param_decl_ref <"MBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>) -> (kgen.none )>, <[DeinitMem, ByrefResult], <false, false>, <1, Default>>, <[<"move", Kw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"MBox", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"MBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>, kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"MBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block288v1(r2_v50: kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"MBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>, r3_v51: kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"MBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) !5:
        r4_v52 = kgen.struct_gep (r2_v50) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"MBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !6;
        r0_v53 = pop.load (r4_v52) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !7;
        r5_v54 = kgen.struct_gep (r3_v51) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"MBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !8;
        pop.store (r0_v53, r5_v54) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !9;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier KBox___deinit__, mojito_symbol: builtin.string "KBox.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"KBox" [Val(kgen.param_decl_ref <"KBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block289v1(r13_v55: kgen.pointer <lit.struct <"KBox" [Val(kgen.param_decl_ref <"KBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) !10:
        r14_v56 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>)> !11;
        r15_v57 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>)> !12;
        r16_v58 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !13;
        r0_v59 = kgen.param_constant () [] [value: kgen.param_decl_ref <"KBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !14;
        r2_v60 = kgen.param_constant () [] [value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString(" "))>)]> | Constant(Str(" "))>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString(" "))>)]>)> !15;
        r17_v61 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>)> !16;
        pop.stack_alloc_lifetime_start (r17_v61) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> ()> !17;
        r18_v62 = kgen.call (r2_v60, r17_v61) [] [callee: kgen.func_symbol <"StringSpan.__init__$ov$StringLiteral$V$value$lit", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(mojito.param <kgen.string  | Constant(KgenString(" "))>)] : kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, kgen.string ], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"StringSpan.__init__@decl5", 0, "$value_lit"> : kgen.string )]>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"lit", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>, <"$value_lit", Inferred, NotVararg, Absent>] {}>, [Value<"StringSpan", 0>, Origin<"StringSpan", 1, true, Absent>, Origin<"StringSpan", 2, false, Some(<"StringSpan", 1, "$_mlir_origin_origin">)>, Value<"StringSpan.__init__@decl5", 0>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString(" "))>)]>, kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> (kgen.none )> !18;
        r3_v63 = pop.load (r17_v61) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> (lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>)> !19;
        pop.stack_alloc_lifetime_end (r17_v61) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> ()> !20;
        pop.stack_alloc_lifetime_start (r14_v56) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> ()> !21;
        pop.store (r3_v63, r14_v56) [] []: <(lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> ()> !22;
        r4_v64 = mojito.pointer_convert (r14_v56) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> (lit.ref <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !23;
        r5_v65 = kgen.param_constant () [] [value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("\n"))>)]> | Constant(Str("\n"))>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("\n"))>)]>)> !24;
        r19_v66 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>)> !25;
        pop.stack_alloc_lifetime_start (r19_v66) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> ()> !26;
        r20_v67 = kgen.call (r5_v65, r19_v66) [] [callee: kgen.func_symbol <"StringSpan.__init__$ov$StringLiteral$V$value$lit", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(mojito.param <kgen.string  | Constant(KgenString("\n"))>)] : kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, kgen.string ], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"StringSpan.__init__@decl5", 0, "$value_lit"> : kgen.string )]>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"lit", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>, <"$value_lit", Inferred, NotVararg, Absent>] {}>, [Value<"StringSpan", 0>, Origin<"StringSpan", 1, true, Absent>, Origin<"StringSpan", 2, false, Some(<"StringSpan", 1, "$_mlir_origin_origin">)>, Value<"StringSpan.__init__@decl5", 0>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("\n"))>)]>, kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> (kgen.none )> !27;
        r6_v68 = pop.load (r19_v66) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> (lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>)> !28;
        pop.stack_alloc_lifetime_end (r19_v66) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> ()> !29;
        pop.stack_alloc_lifetime_start (r15_v57) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> ()> !30;
        pop.store (r6_v68, r15_v57) [] []: <(lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> ()> !31;
        r7_v69 = mojito.pointer_convert (r15_v57) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> (lit.ref <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !32;
        r8_v70 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> (lit.struct <"Bool" []>)> !33;
        r9_v71 = kgen.param_constant () [] [value: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"__module$std$io$file$descriptor$BorrowedFileDescriptor" [Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$default$__module$std$io$io$print$file" []>)>]> : lit.struct <"__module$std$io$file$descriptor$BorrowedFileDescriptor" [Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>]>]: <() -> (lit.struct <"__module$std$io$file$descriptor$BorrowedFileDescriptor" [Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>]>)> !34;
        pop.stack_alloc_lifetime_start (r16_v58) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !35;
        pop.store (r0_v59, r16_v58) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !36;
        r10_v72 = mojito.pointer_convert (r16_v58) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !37;
        r11_v73 = kgen.struct_create (r10_v72) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.ref_pack <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], lit.origin_union [] : lit.origin <Known(false)>>)> !38;
        r12_v74 = kgen.struct_create (r11_v73) [] []: <(lit.ref_pack <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], lit.origin_union [] : lit.origin <Known(false)>>) -> (lit.struct <"VariadicPack" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_union [] : lit.origin <Known(false)>>, Origin<lit.origin_union [] : lit.origin <Known(false)>>, Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Writable"])>), Val(mojito.param <mojito.meta_tuple <(kgen.type )> | Constant(Tuple[mojito.param <kgen.type  | Constant(Type(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>))>])>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>)> !39;
        r1_v75 = kgen.call (r12_v74, r4_v64, r7_v69, r8_v70, r9_v71) [] [callee: kgen.func_symbol <"__module$std$io$io$print", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(mojito.param <mojito.meta_tuple <(kgen.type )> | Constant(Tuple[mojito.param <kgen.type  | Constant(Type(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>))>])>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)] : kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>, lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>, lit.origin <Known(false)>, lit.origin <Known(false)>, lit.trait <"Writable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Writable"])>), Val(kgen.param_decl_ref <"__module$std$io$io$print", 8, "Ts"> : kgen.param_list <lit.trait <"Writable">>)]>], kgen.func <builtin.function <(kgen.param <Binder<<"__module$std$io$io$print", 8, "*Ts"> ["Writable"]; ; >>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 2> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Bool" []>, lit.struct <"__module$std$io$file$descriptor$BorrowedFileDescriptor" [Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>]>) -> (kgen.none )>, <[Unspelled, Unspelled, Unspelled, Unspelled, OwnedInMem], <false, false>, <3, Default>>, <[<"", PosOrKw, PosVararg, Absent>, <"sep", Kw, NotVararg, Argument(Construct<"StringSpan.__init__$ov$StringLiteral$V$value$lit", String(" "), Absent [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(mojito.param <kgen.string  | Constant(KgenString(" "))>)]>)>, <"end", Kw, NotVararg, Argument(Construct<"StringSpan.__init__$ov$StringLiteral$V$value$lit", String("\n"), Absent [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(mojito.param <kgen.string  | Constant(KgenString("\n"))>)]>)>, <"flush", Kw, NotVararg, Argument(Bool(false))>, <"file", Kw, NotVararg, Argument(Evaluate<"$default$__module$std$io$io$print$file" []>)>] {}>>, <[<"$mut_sep", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_sep", Inferred, NotVararg, Absent>, <"$origin_sep", Inferred, NotVararg, Absent>, <"$mut_end", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_end", Inferred, NotVararg, Absent>, <"$origin_end", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_file", Inferred, NotVararg, Absent>, <"$origin_file", Inferred, NotVararg, Absent>, <"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Value<"__module$std$io$io$print", 0>, Origin<"__module$std$io$io$print", 1, true, Absent>, Origin<"__module$std$io$io$print", 2, false, Some(<"__module$std$io$io$print", 1, "$_mlir_origin_$origin_sep">)>, Value<"__module$std$io$io$print", 3>, Origin<"__module$std$io$io$print", 4, true, Absent>, Origin<"__module$std$io$io$print", 5, false, Some(<"__module$std$io$io$print", 4, "$_mlir_origin_$origin_end">)>, Origin<"__module$std$io$io$print", 6, true, Absent>, Origin<"__module$std$io$io$print", 7, false, Some(<"__module$std$io$io$print", 6, "$_mlir_origin_$origin_file">)>, Type<"__module$std$io$io$print", 8, Absent, Absent>, Value<"__module$std$io$io$print", 9>]>>, mojito_call: mojito.call <Absent, Some(0), []>]: <(lit.struct <"VariadicPack" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_union [] : lit.origin <Known(false)>>, Origin<lit.origin_union [] : lit.origin <Known(false)>>, Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Writable"])>), Val(mojito.param <mojito.meta_tuple <(kgen.type )> | Constant(Tuple[mojito.param <kgen.type  | Constant(Type(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>))>])>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, lit.ref <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>, lit.struct <"Bool" []>, lit.struct <"__module$std$io$file$descriptor$BorrowedFileDescriptor" [Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>]>) -> (kgen.none )> !40;
        pop.stack_alloc_lifetime_end (r15_v57) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> ()> !41;
        pop.stack_alloc_lifetime_end (r14_v56) [] []: <(kgen.pointer <lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>, Known(0)>) -> ()> !42;
        pop.stack_alloc_lifetime_end (r16_v58) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !43;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier fi, mojito_symbol: builtin.string "fi", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(lit.ref <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"b", PosOrKw, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"fi", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block290v1(r4_v76: kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) !44:
        r5_v77 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>)> !45;
        r3_v78 = mojito.pointer_convert (r4_v76) [] []: <(kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (lit.ref <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !46;
        r7_v79 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>)> !47;
        pop.stack_alloc_lifetime_start (r7_v79) [] []: <(kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> ()> !48;
        r8_v80 = kgen.call (r3_v78, r7_v79) [] [callee: kgen.func_symbol <"IBox.__copyinit__", [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)] : kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(lit.ref <lit.struct <"IBox" [Val(kgen.param_decl_ref <"IBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"IBox" [Val(kgen.param_decl_ref <"IBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <1, Default>>, <[<"copy", Kw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"IBox", 0>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>, kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.none )> !49;
        r0_v81 = pop.load (r7_v79) [] []: <(kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>)> !50;
        pop.stack_alloc_lifetime_end (r7_v79) [] []: <(kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> ()> !51;
        pop.stack_alloc_lifetime_start (r5_v77) [] []: <(kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> ()> !52;
        pop.store (r0_v81, r5_v77) [] []: <(lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> ()> !53;
        r6_v82 = kgen.struct_gep (r5_v77) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !54;
        r1_v83 = pop.load (r6_v82) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !55;
        pop.stack_alloc_lifetime_end (r5_v77) [] []: <(kgen.pointer <lit.struct <"IBox" [Val(kgen.param_decl_ref <"fi", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> ()> !56;
        hlcf.return r1_v83
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier fm, mojito_symbol: builtin.string "fm", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(lit.ref <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"b", PosOrKw, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"fm", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block291v1(r4_v84: kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) !57:
        r5_v85 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>)> !58;
        r3_v86 = pop.load (r4_v84) [] []: <(kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>)> !59;
        r7_v87 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>)> !60;
        pop.stack_alloc_lifetime_start (r7_v87) [] []: <(kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> ()> !61;
        r8_v88 = kgen.call (r3_v86, r7_v87) [] [callee: kgen.func_symbol <"MBox.__moveinit__", [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)] : kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(lit.ref <lit.struct <"MBox" [Val(kgen.param_decl_ref <"MBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"MBox" [Val(kgen.param_decl_ref <"MBox", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>) -> (kgen.none )>, <[DeinitMem, ByrefResult], <false, false>, <1, Default>>, <[<"move", Kw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"MBox", 0>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.none )> !62;
        r0_v89 = pop.load (r7_v87) [] []: <(kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>)> !63;
        pop.stack_alloc_lifetime_end (r7_v87) [] []: <(kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> ()> !64;
        pop.stack_alloc_lifetime_start (r5_v85) [] []: <(kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> ()> !65;
        pop.store (r0_v89, r5_v85) [] []: <(lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> ()> !66;
        r6_v90 = kgen.struct_gep (r5_v85) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !67;
        r1_v91 = pop.load (r6_v90) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !68;
        pop.stack_alloc_lifetime_end (r5_v85) [] []: <(kgen.pointer <lit.struct <"MBox" [Val(kgen.param_decl_ref <"fm", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> ()> !69;
        hlcf.return r1_v91
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier fk, mojito_symbol: builtin.string "fk", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>], kgen.func <builtin.function <(lit.ref <lit.struct <"KBox" [Val(kgen.param_decl_ref <"fk", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"b", PosOrKw, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"fk", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"KBox" [Val(kgen.param_decl_ref <"fk", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block292v1(r2_v92: kgen.pointer <lit.struct <"KBox" [Val(kgen.param_decl_ref <"fk", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) !70:
        r0_v93 = mojito.pointer_convert (r2_v92) [] []: <(kgen.pointer <lit.struct <"KBox" [Val(kgen.param_decl_ref <"fk", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, Known(0)>) -> (lit.ref <lit.struct <"KBox" [Val(kgen.param_decl_ref <"fk", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !71;
        r1_v94 = kgen.call (r0_v93) [] [callee: kgen.func_symbol <"KBox.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"KBox" [Val(kgen.param_decl_ref <"fk", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !72;
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier StringSpan___init___ov_StringLiteral_V_value_lit, mojito_symbol: builtin.string "StringSpan.__init__$ov$StringLiteral$V$value$lit", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, kgen.string ], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"StringSpan.__init__@decl5", 0, "$value_lit"> : kgen.string )]>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"lit", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>, <"$value_lit", Inferred, NotVararg, Absent>] {}>, [Value<"StringSpan", 0>, Origin<"StringSpan", 1, true, Absent>, Origin<"StringSpan", 2, false, Some(<"StringSpan", 1, "$_mlir_origin_origin">)>, Value<"StringSpan.__init__@decl5", 0>]>, inlineLevel: builtin.integer <1: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"StringSpan.__init__@decl5", 0, "$value_lit"> : kgen.string )]>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier __module_std_io_io_print, mojito_symbol: builtin.string "__module$std$io$io$print", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>, lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>, lit.origin <Known(false)>, lit.origin <Known(false)>, lit.trait <"Writable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Writable"])>), Val(kgen.param_decl_ref <"__module$std$io$io$print", 8, "Ts"> : kgen.param_list <lit.trait <"Writable">>)]>], kgen.func <builtin.function <(kgen.param <Binder<<"__module$std$io$io$print", 8, "*Ts"> ["Writable"]; ; >>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 2> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Bool" []>, lit.struct <"__module$std$io$file$descriptor$BorrowedFileDescriptor" [Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>]>) -> (kgen.none )>, <[Unspelled, Unspelled, Unspelled, Unspelled, OwnedInMem], <false, false>, <3, Default>>, <[<"", PosOrKw, PosVararg, Absent>, <"sep", Kw, NotVararg, Argument(Construct<"StringSpan.__init__$ov$StringLiteral$V$value$lit", String(" "), Absent [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(mojito.param <kgen.string  | Constant(KgenString(" "))>)]>)>, <"end", Kw, NotVararg, Argument(Construct<"StringSpan.__init__$ov$StringLiteral$V$value$lit", String("\n"), Absent [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(mojito.param <kgen.string  | Constant(KgenString("\n"))>)]>)>, <"flush", Kw, NotVararg, Argument(Bool(false))>, <"file", Kw, NotVararg, Argument(Evaluate<"$default$__module$std$io$io$print$file" []>)>] {}>>, <[<"$mut_sep", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_sep", Inferred, NotVararg, Absent>, <"$origin_sep", Inferred, NotVararg, Absent>, <"$mut_end", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_end", Inferred, NotVararg, Absent>, <"$origin_end", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_file", Inferred, NotVararg, Absent>, <"$origin_file", Inferred, NotVararg, Absent>, <"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Value<"__module$std$io$io$print", 0>, Origin<"__module$std$io$io$print", 1, true, Absent>, Origin<"__module$std$io$io$print", 2, false, Some(<"__module$std$io$io$print", 1, "$_mlir_origin_$origin_sep">)>, Value<"__module$std$io$io$print", 3>, Origin<"__module$std$io$io$print", 4, true, Absent>, Origin<"__module$std$io$io$print", 5, false, Some(<"__module$std$io$io$print", 4, "$_mlir_origin_$origin_end">)>, Origin<"__module$std$io$io$print", 6, true, Absent>, Origin<"__module$std$io$io$print", 7, false, Some(<"__module$std$io$io$print", 6, "$_mlir_origin_$origin_file">)>, Type<"__module$std$io$io$print", 8, Absent, Absent>, Value<"__module$std$io$io$print", 9>]>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <(kgen.param <Binder<<"__module$std$io$io$print", 8, "*Ts"> ["Writable"]; ; >>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 2, "$origin_sep"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 0, "$mut_sep"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 5, "$origin_end"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$io$io$print", 3, "$mut_end"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 2> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Bool" []>, lit.struct <"__module$std$io$file$descriptor$BorrowedFileDescriptor" [Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>, Origin<kgen.param_decl_ref <"__module$std$io$io$print", 7, "$origin_file"> : lit.origin <Known(false)>>]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2, r3]]
!1 = @[fused[fused<mojito.span <173, 179, Absent>>["lifecycle_member.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r4]]
!2 = @[fused[fused<mojito.span <173, 179, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <173, 179, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <164, 179, Absent>>["lifecycle_member.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r5]]
!4 = @[fused[fused<mojito.span <164, 179, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2, r3]]
!6 = @[fused[fused<mojito.span <351, 357, Absent>>["lifecycle_member.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r4]]
!7 = @[fused[fused<mojito.span <351, 357, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <351, 357, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!8 = @[fused[fused<mojito.span <342, 357, Absent>>["lifecycle_member.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r5]]
!9 = @[fused[fused<mojito.span <342, 357, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!10 = @[fused[?]], [builtin_given_names = builtin.given_names [r13]]
!11 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r14]]
!12 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r15]]
!13 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r16]]
!14 = @[fused[fused<mojito.span <509, 515, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <509, 515, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!15 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!16 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!17 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!18 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r18]]
!19 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!20 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!21 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!22 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!23 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!24 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!25 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r19]]
!26 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!27 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r20]]
!28 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!29 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!30 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!31 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!32 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!33 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!34 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!35 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!36 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!37 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!38 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!39 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!40 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!41 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!42 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!43 = @[fused[fused<mojito.span <503, 516, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!44 = @[fused[?]], [builtin_given_names = builtin.given_names [r4]]
!45 = @[name: "c", loc: (fused[fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r5]]
!46 = @[fused[fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!47 = @[fused[fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!48 = @[fused[fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!49 = @[fused[fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!50 = @[fused[fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!51 = @[fused[fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!52 = @[fused[fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!53 = @[fused[fused<mojito.span <566, 567, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!54 = @[fused[fused<mojito.span <579, 582, Absent>>["lifecycle_member.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r6]]
!55 = @[fused[fused<mojito.span <579, 582, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <579, 582, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!56 = @[fused[fused<mojito.span <579, 582, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!57 = @[fused[?]], [builtin_given_names = builtin.given_names [r4]]
!58 = @[name: "c", loc: (fused[fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r5]]
!59 = @[fused[fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!60 = @[fused[fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!61 = @[fused[fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!62 = @[fused[fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!63 = @[fused[fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!64 = @[fused[fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!65 = @[fused[fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!66 = @[fused[fused<mojito.span <636, 638, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!67 = @[fused[fused<mojito.span <650, 653, Absent>>["lifecycle_member.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r6]]
!68 = @[fused[fused<mojito.span <650, 653, Absent>>["lifecycle_member.mojo": line: 0, column: 0], fused<mojito.span <650, 653, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!69 = @[fused[fused<mojito.span <650, 653, Absent>>["lifecycle_member.mojo": line: 0, column: 0]]], []
!70 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!71 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!72 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
