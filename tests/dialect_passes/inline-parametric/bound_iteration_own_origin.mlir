builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Absable, mojito_symbol: builtin.string "Absable", params: builtin.type kgen.generator <[lit.trait <"Absable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Absable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___abs___ov_, mojito_symbol: builtin.string "__trait_dispatch.__abs__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__abs__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block3v1(v0: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Boolable, mojito_symbol: builtin.string "Boolable", params: builtin.type kgen.generator <[lit.trait <"Boolable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Boolable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block4v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___bool___ov_, mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__bool__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block5v1(v1: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Comparable, mojito_symbol: builtin.string "Comparable", params: builtin.type kgen.generator <[lit.trait <"Comparable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Comparable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Equatable"]>]: <() -> ()>
    {
      ^block6v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___lt___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__lt__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block7v1(v2: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v3: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___gt___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__gt__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block8v1(v4: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v5: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___le___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__le__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block9v1(v6: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v7: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___ge___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__ge__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block10v1(v8: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v9: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Defaultable, mojito_symbol: builtin.string "Defaultable", params: builtin.type kgen.generator <[lit.trait <"Defaultable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Defaultable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block11v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___init___ov_, mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, sourceName: builtin.string "__init__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block12v1(v10: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Equatable, mojito_symbol: builtin.string "Equatable", params: builtin.type kgen.generator <[lit.trait <"Equatable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Equatable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block13v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___eq___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", Pos, NotVararg, Absent>, <"other", Pos, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__eq__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block14v1(v11: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v12: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___ne___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", Pos, NotVararg, Absent>, <"other", Pos, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__ne__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block15v1(v13: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v14: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Floatable, mojito_symbol: builtin.string "Floatable", params: builtin.type kgen.generator <[lit.trait <"Floatable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Floatable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block16v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___float___ov_, mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, sourceName: builtin.string "__float__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block17v1(v15: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Hashable, mojito_symbol: builtin.string "Hashable", params: builtin.type kgen.generator <[lit.trait <"Hashable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Hashable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block18v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___hash___ov_Some_u5B__u5F__u5F_module_u24_std_u24_hash_u24_hasher_u24_Hasher_u5D___u5F__u5F_module_u24_std_u24_hash_u24_hasher_u24_Hasher, mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"__module$std$hash$hasher$Hasher">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Hashable.__hash__", 0, "Some[__module$std$hash$hasher$Hasher]"> ["__module$std$hash$hasher$Hasher"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Mut], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"hasher", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[__module$std$hash$hasher$Hasher]", Inferred, NotVararg, Absent>] {}>, [Type<"Hashable.__hash__", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Hashable.__hash__", 0, "Some[__module$std$hash$hasher$Hasher]"> ["__module$std$hash$hasher$Hasher"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "__hash__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block19v1(v16: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v17: lit.ref <kgen.param <Binder<<"Hashable.__hash__", 0, "Some[__module$std$hash$hasher$Hasher]"> ["__module$std$hash$hasher$Hasher"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Indexer, mojito_symbol: builtin.string "Indexer", params: builtin.type kgen.generator <[lit.trait <"Indexer">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Indexer", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block20v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___mlir_index___ov_, mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (mojito.index )>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (mojito.index )>, sourceName: builtin.string "__mlir_index__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block21v1(v18: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Intable, mojito_symbol: builtin.string "Intable", params: builtin.type kgen.generator <[lit.trait <"Intable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Intable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block22v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___int___ov_, mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, sourceName: builtin.string "__int__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block23v1(v19: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier RegisterPassable, mojito_symbol: builtin.string "RegisterPassable", params: builtin.type kgen.generator <[lit.trait <"RegisterPassable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"RegisterPassable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Movable"]>]: <() -> ()>
    {
      ^block24v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Roundable, mojito_symbol: builtin.string "Roundable", params: builtin.type kgen.generator <[lit.trait <"Roundable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Roundable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block25v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___round___ov_, mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__round__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block26v1(v20: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___round___ov_Int, mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$Int", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.param <SelfType>)>, <[Unspelled, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"ndigits", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__round__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block27v1(v21: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v22: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Sized, mojito_symbol: builtin.string "Sized", params: builtin.type kgen.generator <[lit.trait <"Sized">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Sized", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block28v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___len___ov_SelfRead, mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, sourceName: builtin.string "__len__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block29v1(v23: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Stepper, mojito_symbol: builtin.string "Stepper", params: builtin.type kgen.generator <[lit.trait <"Stepper">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Stepper", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Movable"]>]: <() -> ()>
    {
      ^block30v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___next___ov_, mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, <[Mut], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, sourceName: builtin.string "__next__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block31v1(v24: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier TrivialRegisterPassable, mojito_symbol: builtin.string "TrivialRegisterPassable", params: builtin.type kgen.generator <[lit.trait <"TrivialRegisterPassable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"TrivialRegisterPassable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable", "ImplicitlyCopyable", "Movable", "RegisterPassable"]>]: <() -> ()>
    {
      ^block32v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Walkable, mojito_symbol: builtin.string "Walkable", params: builtin.type kgen.generator <[lit.trait <"Walkable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Walkable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block33v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___iter___ov_SelfRef, mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Walkable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Walkable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Iter" []>>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Walkable.__iter__", 0>, Origin<"Walkable.__iter__", 1, true, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Iter" []>>)>, sourceName: builtin.string "__iter__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block34v1(v25: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Writable, mojito_symbol: builtin.string "Writable", params: builtin.type kgen.generator <[lit.trait <"Writable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Writable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block35v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_to_ov_Some_u5B_Writer_u5D__Writer, mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Writer">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Mut], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"writer", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[Writer]", Inferred, NotVararg, Absent>] {}>, [Type<"Writable.write_to", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "write_to", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block36v1(v26: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v27: lit.ref <kgen.param <Binder<<"Writable.write_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_repr_to_ov_Some_u5B_Writer_u5D__Writer, mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Writer">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_repr_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Mut], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"writer", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[Writer]", Inferred, NotVararg, Absent>] {}>, [Type<"Writable.write_repr_to", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_repr_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "write_repr_to", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block37v1(v28: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v29: lit.ref <kgen.param <Binder<<"Writable.write_repr_to", 0, "Some[Writer]"> ["Writer"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Writer, mojito_symbol: builtin.string "Writer", params: builtin.type kgen.generator <[lit.trait <"Writer">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Writer", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block38v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_string_ov_StringSpan__u24_mut_u5F_string_Bool, mojito_symbol: builtin.string "__trait_dispatch.write_string$ov$StringSpan$$u24$mut$u5F$string$Bool", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"string", PosOrKw, NotVararg, Absent>] {}>>, <[<"$mut_string", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_string", Inferred, NotVararg, Absent>, <"$origin_string", Inferred, NotVararg, Absent>] {}>, [Value<"Writer.write_string", 0>, Origin<"Writer.write_string", 1, true, Absent>, Origin<"Writer.write_string", 2, false, Some(<"Writer.write_string", 1, "$_mlir_origin_$origin_string">)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "write_string", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block39v1(v30: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, v31: lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Writer.write_string", 2, "$origin_string"> : lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_ov__u2A_Ts_Writable_ctv0, mojito_symbol: builtin.string "__trait_dispatch.write$ov$$u2A$Ts$Writable$ctv0", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Writable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Writable"])>), Val(kgen.param_decl_ref <"Writer.write", 0, "Ts"> : kgen.param_list <lit.trait <"Writable">>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, kgen.param <Binder<<"Writer.write", 0, "*Ts"> ["Writable"]; ; >>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"", PosOrKw, PosVararg, Absent>] {}>>, <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Type<"Writer.write", 0, Absent, Absent>, Value<"Writer.write", 1>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, kgen.param <Binder<<"Writer.write", 0, "*Ts"> ["Writable"]; ; >>) -> (kgen.none )>, sourceName: builtin.string "write", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block40v1(v32: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, v33: kgen.param <Binder<<"Writer.write", 0, "*Ts"> ["Writable"]; ; >>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_enum_like_EnumLike, mojito_symbol: builtin.string "__module$std$builtin$enum$like$EnumLike", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$enum$like$EnumLike">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$enum$like$EnumLike", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["__module$std$builtin$enum$like$SumType"]>]: <() -> ()>
    {
      ^block41v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_enum_like_SumType, mojito_symbol: builtin.string "__module$std$builtin$enum$like$SumType", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$enum$like$SumType">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$enum$like$SumType", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block42v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__get_sum_discriminant_ov_, mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, sourceName: builtin.string "_get_sum_discriminant", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block43v1(v34: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_enum_like_UnionLike, mojito_symbol: builtin.string "__module$std$builtin$enum$like$UnionLike", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$enum$like$UnionLike">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$enum$like$UnionLike", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["__module$std$builtin$enum$like$SumType"]>]: <() -> ()>
    {
      ^block44v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__unsafe_get_union_payload_ov__ct_id, mojito_symbol: builtin.string "__trait_dispatch._unsafe_get_union_payload$ov$$ct$id", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.param <Expr(kgen.param_list_get <kgen.get_witness <kgen.type <kgen.param <SelfType>> : kgen.type , "__module$std$builtin$enum$like$UnionLike", "_union_case_types"> : kgen.param_list <lit.trait <"AnyType">>, kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 2, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : lit.trait <"AnyType">)>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>, <"id", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 0>, Origin<"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 1, true, Absent>, Value<"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 2>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.param <Expr(kgen.param_list_get <kgen.get_witness <kgen.type <kgen.param <SelfType>> : kgen.type , "__module$std$builtin$enum$like$UnionLike", "_union_case_types"> : kgen.param_list <lit.trait <"AnyType">>, kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 2, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : lit.trait <"AnyType">)>)>, sourceName: builtin.string "_unsafe_get_union_payload", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block45v1(v35: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_floatable_FloatableRaising, mojito_symbol: builtin.string "__module$std$builtin$floatable$FloatableRaising", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$floatable$FloatableRaising">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$floatable$FloatableRaising", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block46v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___float___ov_, mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, sourceName: builtin.string "__float__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block47v1(v36: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_int_IntableRaising, mojito_symbol: builtin.string "__module$std$builtin$int$IntableRaising", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$int$IntableRaising">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$int$IntableRaising", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block48v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___int___ov_, mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, sourceName: builtin.string "__int__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block49v1(v37: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_int__FromInt, mojito_symbol: builtin.string "__module$std$builtin$int$_FromInt", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$int$_FromInt">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$int$_FromInt", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block50v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___init___ov_Int_kw_from_int, mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$Int$kw$from_int", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.none )>, <[ByrefResult, Unspelled], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"from_int", Kw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.none )>, sourceName: builtin.string "__init__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block51v1(v38: kgen.param <SelfType>, v39: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_hash_hasher_Hasher, mojito_symbol: builtin.string "__module$std$hash$hasher$Hasher", params: builtin.type kgen.generator <[lit.trait <"__module$std$hash$hasher$Hasher">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$hash$hasher$Hasher", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block52v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___init___ov_, mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, sourceName: builtin.string "__init__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block53v1(v40: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__update_with_bytes_ov_Span__u24_mut_u5F_data_Bool_UInt8, mojito_symbol: builtin.string "__trait_dispatch._update_with_bytes$ov$Span$$u24$mut$u5F$data$Bool$UInt8", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>, Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"data", PosOrKw, NotVararg, Absent>] {}>>, <[<"$mut_data", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_data", Inferred, NotVararg, Absent>, <"$origin_data", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$hash$hasher$Hasher._update_with_bytes", 0>, Origin<"__module$std$hash$hasher$Hasher._update_with_bytes", 1, true, Absent>, Origin<"__module$std$hash$hasher$Hasher._update_with_bytes", 2, false, Some(<"__module$std$hash$hasher$Hasher._update_with_bytes", 1, "$_mlir_origin_$origin_data">)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>, Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, sourceName: builtin.string "_update_with_bytes", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block54v1(v41: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, v42: lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>, Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>), Origin<kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 2, "$origin_data"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>>]>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__update_with_simd_ov_SIMD__dtype_value___length_value_, mojito_symbol: builtin.string "__trait_dispatch._update_with_simd$ov$SIMD$$dtype$value$$$length$value$", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 0, "$dtype_value"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 1, "$length_value"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"value", PosOrKw, NotVararg, Absent>] {}>>, <[<"$dtype_value", Inferred, NotVararg, Absent>, <"$length_value", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$hash$hasher$Hasher._update_with_simd", 0>, Value<"__module$std$hash$hasher$Hasher._update_with_simd", 1>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 0, "$dtype_value"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 1, "$length_value"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, sourceName: builtin.string "_update_with_simd", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block55v1(v43: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, v44: lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 0, "$dtype_value"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 1, "$length_value"> : lit.struct <"SIMDLength" []>)]>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_update_ov_Some_u5B_Hashable_u5D__Hashable, mojito_symbol: builtin.string "__trait_dispatch.update$ov$Some$u5B$Hashable$u5D$$Hashable", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Hashable">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <Binder<<"__module$std$hash$hasher$Hasher.update", 0, "Some[Hashable]"> ["Hashable"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"value", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[Hashable]", Inferred, NotVararg, Absent>] {}>, [Type<"__module$std$hash$hasher$Hasher.update", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <Binder<<"__module$std$hash$hasher$Hasher.update", 0, "Some[Hashable]"> ["Hashable"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "update", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block56v1(v45: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, v46: lit.ref <kgen.param <Binder<<"__module$std$hash$hasher$Hasher.update", 0, "Some[Hashable]"> ["Hashable"]; ; >>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_finish_ov_, mojito_symbol: builtin.string "__trait_dispatch.finish$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint64))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, sourceName: builtin.string "finish", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block57v1(v47: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_Iterable, mojito_symbol: builtin.string "__module$std$iter$Iterable", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$Iterable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block58v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___iter___ov_SelfRef, mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorType" [Val(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>>]>>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$iter$Iterable.__iter__", 0>, Origin<"__module$std$iter$Iterable.__iter__", 1, true, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorType" [Val(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>>]>>)>, sourceName: builtin.string "__iter__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block59v1(v48: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_IterableOwned, mojito_symbol: builtin.string "__module$std$iter$IterableOwned", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$IterableOwned">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$IterableOwned", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block60v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___iter___ov_SelfVar, mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfVar", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorOwnedType" []>>)>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorOwnedType" []>>)>, sourceName: builtin.string "__iter__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block61v1(v49: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_Iterator, mojito_symbol: builtin.string "__module$std$iter$Iterator", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterator">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$Iterator", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable", "Movable"]>]: <() -> ()>
    {
      ^block62v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___next___ov_, mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, <[Mut], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, sourceName: builtin.string "__next__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block63v1(v50: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_bounds_ov_, mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)]>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)]>)]>)>, sourceName: builtin.string "bounds", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block64v1(v51: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_math_math_CeilDivable, mojito_symbol: builtin.string "__module$std$math$math$CeilDivable", params: builtin.type kgen.generator <[lit.trait <"__module$std$math$math$CeilDivable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$math$math$CeilDivable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block65v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___ceildiv___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__ceildiv__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"denominator", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__ceildiv__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block66v1(v52: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v53: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_math_math_Ceilable, mojito_symbol: builtin.string "__module$std$math$math$Ceilable", params: builtin.type kgen.generator <[lit.trait <"__module$std$math$math$Ceilable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$math$math$Ceilable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block67v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___ceil___ov_, mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__ceil__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block68v1(v54: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_math_math_DivModable, mojito_symbol: builtin.string "__module$std$math$math$DivModable", params: builtin.type kgen.generator <[lit.trait <"__module$std$math$math$DivModable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$math$math$DivModable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["ImplicitlyCopyable"]>]: <() -> ()>
    {
      ^block69v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___divmod___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__divmod__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(kgen.param <SelfType>), Ty(kgen.param <SelfType>)]>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"denominator", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(kgen.param <SelfType>), Ty(kgen.param <SelfType>)]>)>, sourceName: builtin.string "__divmod__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block70v1(v55: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, v56: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_math_math_Floorable, mojito_symbol: builtin.string "__module$std$math$math$Floorable", params: builtin.type kgen.generator <[lit.trait <"__module$std$math$math$Floorable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$math$math$Floorable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block71v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___floor___ov_, mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__floor__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block72v1(v57: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_math_math_Truncable, mojito_symbol: builtin.string "__module$std$math$math$Truncable", params: builtin.type kgen.generator <[lit.trait <"__module$std$math$math$Truncable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$math$math$Truncable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block73v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___trunc___ov_, mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__trunc__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block74v1(v58: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_string_PathLike, mojito_symbol: builtin.string "__module$std$string$PathLike", params: builtin.type kgen.generator <[lit.trait <"__module$std$string$PathLike">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$string$PathLike", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block75v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___fspath___ov_, mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"__module$std$string$String" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"__module$std$string$String" []>)>, sourceName: builtin.string "__fspath__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block76v1(v59: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bag, mojito_symbol: builtin.string "Bag", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>], kgen.none , <[<"m", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"Bag", 0>, Origin<"Bag", 1, true, Absent>, Origin<"Bag", 2, false, Some(<"Bag", 1, "$_mlir_origin_o">)>]>, canonicalTrait: builtin.type lit.trait <"Copyable", "Walkable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"bound_iteration_own_origin", [[Bool(true)], [Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block77v1():
        lit.struct_field () [] [name: builtin.string "n", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bag", 0, "Iter"> : kgen.type >, value: builtin.type lit.struct <"BagIter" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block78v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Bag.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block79v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block80v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block81v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block82v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block83v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block84v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Walkable"]: <() -> ()>
        {
          ^block85v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "Bag.__iter__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier BagIter, mojito_symbol: builtin.string "BagIter", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>], kgen.none , <[<"m", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"BagIter", 0>, Origin<"BagIter", 1, true, Absent>, Origin<"BagIter", 2, false, Some(<"BagIter", 1, "$_mlir_origin_o">)>]>, canonicalTrait: builtin.type lit.trait <"Copyable", "Deinitable", "Stepper">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"bound_iteration_own_origin", [[Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block86v1():
        lit.struct_field () [] [name: builtin.string "left", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"BagIter", 0, "Element"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block87v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "BagIter.copy"]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "Stepper"]: <() -> ()>
        {
          ^block94v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "BagIter.__next__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bool, mojito_symbol: builtin.string "Bool", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$enum$like$EnumLike", "Floatable", "Hashable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.bool", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block95v1():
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
          ^block96v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Bool.copy"]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block103v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Bool.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block104v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Bool.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Bool.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Bool.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Bool.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Bool.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Bool.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block105v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Bool.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Floatable"]: <() -> ()>
        {
          ^block106v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "Bool.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block107v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Bool.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block108v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "Bool.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block109v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$enum$like$EnumLike"]: <() -> ()>
        {
          ^block110v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", value: builtin.string "Bool._get_sum_discriminant"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier DType, mojito_symbol: builtin.string "DType", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Equatable", "Hashable", "ImplicitlyCopyable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.dtype", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block111v1():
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
          ^block112v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "DType.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block113v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block114v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block115v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block116v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block117v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block118v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block119v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "DType.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "DType.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block120v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "DType.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block121v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "DType.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "DType.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier IntLiteral, mojito_symbol: builtin.string "IntLiteral", params: builtin.type kgen.generator <[pop.int_literal ], kgen.none , <[<"value", PosOrKw, NotVararg, Absent>] {}>, [Value<"IntLiteral", 0>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "__module$std$math$math$Ceilable", "Defaultable", "__module$std$math$math$Floorable", "Indexer", "Intable", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.int_literal", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block122v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block123v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "IntLiteral.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block124v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block125v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block126v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block127v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block128v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block129v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block130v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "IntLiteral.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block131v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "IntLiteral.__init__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block132v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "IntLiteral.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block133v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "IntLiteral.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block134v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block135v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "IntLiteral.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block136v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "IntLiteral.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block137v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "IntLiteral.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Optional, mojito_symbol: builtin.string "Optional", params: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Optional", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Copyable", "Defaultable", "Deinitable", "__module$std$builtin$enum$like$UnionLike", "Equatable", "Hashable", "ImplicitlyCopyable", "__module$std$iter$Iterable", "__module$std$iter$IterableOwned", "Movable", "RegisterPassable", "Writable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "type 'Optional' does not conform to 'Deinitable' and must be explicitly destroyed", mojito_struct_decl: mojito.struct_decl <"std.collections.optional", [[Bool(true)], [Conforms<Param(<"Optional", 0, "T">), "Copyable">], [Bool(true)], [Conforms<Param(<"Optional", 0, "T">), "Deinitable">], [Bool(true)], [Conforms<Param(<"Optional", 0, "T">), "Equatable">], [Conforms<Param(<"Optional", 0, "T">), "Hashable">], [Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">], [Conforms<Param(<"Optional", 0, "T">), "Copyable">], [And<Conforms<Param(<"Optional", 0, "T">), "Movable">, Conforms<Param(<"Optional", 0, "T">), "Deinitable">>], [Conforms<Param(<"Optional", 0, "T">), "Movable">], [Conforms<Param(<"Optional", 0, "T">), "RegisterPassable">], [Conforms<Param(<"Optional", 0, "T">), "Writable">]], [<"__copyinit__", "Optional.__copyinit__">, <"__deinit__", "Optional.__deinit__">, <"__moveinit__", "Optional.__moveinit__">], [<"and_then", false>, <"deinit_assert_empty", false>, <"deinit_with", false>, <"map", false>, <"or_else", false>], false, [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"IteratorType", [Value(<"Optional.IteratorType", 0, "iterable_mut">), Origin(<"Optional.IteratorType", 1, "$_mlir_origin_iterable_origin">), Origin(<"Optional.IteratorType", 2, "iterable_origin">)], lit.struct <"__module$std$collections$optional$_OptionalIter" [Val(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Optional.IteratorType", 2, "iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Optional.IteratorType", 2, "iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>>]>>, <"_union_elt_type_for_case", [Value(<"Optional._union_elt_type_for_case", 0, "id">)], kgen.param <Expr(kgen.param_list_get <kgen.param_list <mojito.param <lit.trait <"AnyType"> | Constant(Type(lit.struct <"Tuple" []>))>, kgen.type <kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>> : lit.trait <"AnyType">> : kgen.param_list <lit.trait <"AnyType">>, kgen.param_decl_ref <"Optional._union_elt_type_for_case", 0, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : lit.trait <"AnyType">)>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_iterable_origin", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Optional.IteratorType", 0>, Origin<"Optional.IteratorType", 1, true, Absent>, Origin<"Optional.IteratorType", 2, false, Some(<"Optional.IteratorType", 1, "$_mlir_origin_iterable_origin">)>]>, kgen.type <lit.struct <"__module$std$collections$optional$_OptionalIter" [Val(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Optional.IteratorType", 2, "iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Optional.IteratorType", 2, "iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type >, <"_union_elt_type_for_case", kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>], kgen.none , <[<"id", PosOrKw, NotVararg, Absent>] {}>, [Value<"Optional._union_elt_type_for_case", 0>]>, kgen.type <kgen.param <Expr(kgen.param_list_get <kgen.param_list <mojito.param <lit.trait <"AnyType"> | Constant(Type(lit.struct <"Tuple" []>))>, kgen.type <kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>> : lit.trait <"AnyType">> : kgen.param_list <lit.trait <"AnyType">>, kgen.param_decl_ref <"Optional._union_elt_type_for_case", 0, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : lit.trait <"AnyType">)>> : kgen.type >]>]: <() -> ()>
    {
      ^block138v1():
        lit.struct_field () [] [name: builtin.string "data", type: builtin.type lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>), Origin<lit.origin_union [] : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_none", type: builtin.type lit.struct <"Tuple" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 1, "IteratorOwnedType"> : kgen.type >, value: builtin.type lit.struct <"__module$std$collections$optional$_OptionalOwnedIter" [Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 2, "_enum_is_exhaustive"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 3, "_sum_case_names"> : mojito.meta_tuple <(kgen.string , kgen.string )>>, value: mojito.param <mojito.meta_tuple <(kgen.string , kgen.string )> | Constant(Tuple[mojito.param <kgen.string  | Constant(KgenString("none"))>, mojito.param <kgen.string  | Constant(KgenString("some"))>])>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 4, "_union_case_types"> : kgen.param_list <lit.trait <"AnyType">>>, value: kgen.param_list <mojito.param <lit.trait <"AnyType"> | Constant(Type(lit.struct <"Tuple" []>))>, kgen.type <kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>> : lit.trait <"AnyType">> : kgen.param_list <lit.trait <"AnyType">>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "Copyable">, Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block139v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Optional.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block140v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "Copyable">, Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">, Conforms<Param(<"Optional", 0, "T">), "Movable">, Conforms<Param(<"Optional", 0, "T">), "RegisterPassable">]>]: <() -> ()>
        {
          ^block141v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "Deinitable">]>]: <() -> ()>
        {
          ^block142v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block143v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block144v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block145v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block146v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Optional.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block147v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Optional.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block148v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Optional.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Optional.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block149v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Optional.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block150v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Optional.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Optional.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$enum$like$UnionLike"]: <() -> ()>
        {
          ^block151v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", value: builtin.string "Optional._get_sum_discriminant"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._unsafe_get_union_payload$ov$$ct$id", value: builtin.string "Optional._unsafe_get_union_payload"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterable"]: <() -> ()>
        {
          ^block152v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "Optional.__iter__$ov$SelfRef"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$IterableOwned"]: <() -> ()>
        {
          ^block153v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfVar", value: builtin.string "Optional.__iter__$ov$SelfVar"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Origin, mojito_symbol: builtin.string "Origin", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"_mlir_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Origin", 0>, Origin<"Origin", 1, true, Absent>]>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.origin", [[Bool(true)]], [], [], false, [], [], [<"_get_element", kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>], kgen.none , <[<"index", PosOrKw, NotVararg, Absent>] {}>, [Value<"Origin._get_element", 0>]>, lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_element <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>>, <"_get_owned_interior", kgen.generator <[kgen.string , lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>], kgen.none , <[<"$value_name", Inferred, NotVararg, Absent>, <"name", PosOrKw, NotVararg, Absent>] {}>, [Value<"Origin._get_owned_interior", 0>, Value<"Origin._get_owned_interior", 1>]>, lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>>]>]: <() -> ()>
    {
      ^block154v1():
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Origin", 0, "_subtree"> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>>, value: lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_subtree <kgen.param_decl_ref <"Origin", 1, "_mlir_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>>]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block155v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Origin.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block156v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block157v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block158v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block159v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block160v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block161v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier ParameterList, mojito_symbol: builtin.string "ParameterList", params: builtin.type kgen.generator <[lit.trait <"AnyType">, kgen.param_list <kgen.param <Binder<<"ParameterList", 0, "T"> ["AnyType"]; ; >>>], kgen.none , <[<"T", Inferred, NotVararg, Absent>, <"values", PosOrKw, NotVararg, Absent>] {}>, [Type<"ParameterList", 0, Absent, Absent>, Value<"ParameterList", 1>]>, canonicalTrait: builtin.type lit.trait <"Sized", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.variadics", [[Bool(true)], [Bool(true)], [Conforms<Param(<"ParameterList", 0, "T">), "Writable">]], [], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [<"empty_of", [Type(<"ParameterList.empty_of", 0, "T">)], lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.empty_of", 0, "T"> ["AnyType"]; ; >>), Val(mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>)]>>, <"of", [Type(<"ParameterList.of", 0, "T">), Type(<"ParameterList.of", 1, "*values">)], lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"ParameterList.of", 1, "values.values"> : kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>)]>>], [<"empty_of", kgen.generator <[lit.trait <"AnyType">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"ParameterList.empty_of", 0, Absent, Absent>]>, kgen.type <lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.empty_of", 0, "T"> ["AnyType"]; ; >>), Val(mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>)]>> : kgen.type >, <"of", kgen.generator <[lit.trait <"AnyType">, kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>, lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"ParameterList.of", 1, "values.values"> : kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>)]>], kgen.none , <[<"T", Inferred, NotVararg, Absent>, <"values.values", Inferred, NotVararg, Absent>, <"*values", PosOrKw, PosVararg, Absent>] {}>, [Type<"ParameterList.of", 0, Absent, Absent>, Value<"ParameterList.of", 1>, Value<"ParameterList.of", 2>]>, kgen.type <lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"ParameterList.of", 1, "values.values"> : kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>)]>> : kgen.type >]>]: <() -> ()>
    {
      ^block162v1():
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"ParameterList", 0, "_mlir_type"> : kgen.type >, value: builtin.type kgen.param_list <kgen.param <Binder<<"ParameterList", 0, "T"> ["AnyType"]; ; >>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"ParameterList", 1, "length"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>>, value: kgen.param_list_size <kgen.param_decl_ref <"ParameterList", 1, "values"> : kgen.param_list <kgen.param <Binder<<"ParameterList", 0, "T"> ["AnyType"]; ; >>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block163v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "ParameterList.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block164v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block165v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block166v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block167v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block168v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block169v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block170v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "ParameterList.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block171v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "ParameterList.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "ParameterList.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <"Absable", "Boolable", "__module$std$math$math$Ceilable", "__module$std$math$math$CeilDivable", "Comparable", "Defaultable", "__module$std$math$math$DivModable", "Equatable", "__module$std$math$math$Floorable", "Hashable", "Indexer", "Intable", "Roundable", "Sized", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable", "__module$std$builtin$int$_FromInt">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"_T", [Type(<"Self._T", 0, "length">)], lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>>], [<"_T", kgen.generator <[lit.struct <"SIMDLength" []>], kgen.none , <[<"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"Self._T", 0>]>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type >]>]: <() -> ()>
    {
      ^block172v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 0, "_Mask"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(bool))>]>)>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 1, "_mlir_type"> : kgen.type >, value: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 2, "MAX"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_or_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_or_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 3, "MAX_FINITE"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 4, "MIN"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_or_neg_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_or_neg_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 5, "MIN_FINITE"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 6, "max"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_or_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_or_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 7, "max_finite"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$max_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 8, "min"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_or_neg_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_or_neg_inf" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 9, "min_finite"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: lit.struct <["_mlir_value": kgen.simd_splat <lit.struct_extract <kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, "_mlir_value"> : kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>> : kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"SIMD.__init__$ov$Scalar$dtype$" []>)>, kgen.type <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : kgen.type , kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"DType" []>) -> (lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$utils$numerics$min_finite" []>)>, kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block173v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMD.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block174v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block175v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block176v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block177v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block178v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block179v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Absable"]: <() -> ()>
        {
          ^block180v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__abs__$ov$", value: builtin.string "SIMD.__abs__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block181v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "SIMD.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block182v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMD.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMD.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMD.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMD.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block183v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "SIMD.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block184v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block185v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "SIMD.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block186v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMD.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block187v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "SIMD.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Roundable"]: <() -> ()>
        {
          ^block188v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$", value: builtin.string "SIMD.__round__$ov$"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$Int", value: builtin.string "SIMD.__round__$ov$Int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block189v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "SIMD.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block190v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$_FromInt"]: <() -> ()>
        {
          ^block191v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$Int$kw$from_int", value: builtin.string "SIMD.__init__$ov$Int$kw$from_int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$CeilDivable"]: <() -> ()>
        {
          ^block192v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceildiv__$ov$Self", value: builtin.string "SIMD.__ceildiv__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block193v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "SIMD.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$DivModable"]: <() -> ()>
        {
          ^block194v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__divmod__$ov$Self", value: builtin.string "SIMD.__divmod__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block195v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "SIMD.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block196v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "SIMD.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMDLength, mojito_symbol: builtin.string "SIMDLength", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Comparable", "Equatable", "ImplicitlyCopyable", "Indexer", "TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.simd_length", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>], [], []>]: <() -> ()>
    {
      ^block197v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type mojito.index ]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block198v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMDLength.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block199v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block200v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block201v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block202v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block203v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block204v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block205v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMDLength.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMDLength.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMDLength.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMDLength.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block206v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block207v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMDLength.__mlir_index__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Span, mojito_symbol: builtin.string "Span", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Span", 0>, Origin<"Span", 1, true, Absent>, Type<"Span", 2, Absent, Absent>, Origin<"Span", 3, false, Some(<"Span", 1, "$_mlir_origin_origin">)>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Equatable", "ImplicitlyCopyable", "__module$std$iter$Iterable", "Movable", "Sized", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.span", [[Bool(true)], [Conforms<Param(<"Span", 2, "T">), "Equatable">], [Bool(true)], [Conforms<Param(<"Span", 2, "T">), "Copyable">], [Bool(true)], [Bool(true)], [Bool(true)], [Conforms<Param(<"Span", 2, "T">), "Writable">]], [], [], false, [<"__ne__", 1>, <"write_to", 1>], [<"IteratorType", [Value(<"Span.IteratorType", 0, "iterable_mut">), Origin(<"Span.IteratorType", 1, "$_mlir_origin_iterable_origin">), Origin(<"Span.IteratorType", 2, "iterable_origin">)], lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Span", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Span", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>]>>, <"_OriginCastType", [Value(<"Span._OriginCastType", 0, "$_mlir_origin_target_origin">), Value(<"Span._OriginCastType", 1, "target_origin">)], lit.struct <"Span" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Span.IteratorType", 1, "$_mlir_origin_iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Span.IteratorType", 1, "$_mlir_origin_iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>]>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_iterable_origin", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Span.IteratorType", 0>, Origin<"Span.IteratorType", 1, true, Absent>, Origin<"Span.IteratorType", 2, false, Some(<"Span.IteratorType", 1, "$_mlir_origin_iterable_origin">)>]>, kgen.type <lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Span", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"Span", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type >, <"_OriginCastType", kgen.generator <[lit.origin <Expr(kgen.param_decl_ref <"$unbound:mut", 0, "mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"$_mlir_origin_target_origin", Inferred, NotVararg, Absent>, <"target_origin", PosOrKw, NotVararg, Absent>] {}>, [Origin<"Span._OriginCastType", 0, true, Absent>, Origin<"Span._OriginCastType", 1, false, Some(<"Span._OriginCastType", 0, "$_mlir_origin_target_origin">)>]>, kgen.type <lit.struct <"Span" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Span.IteratorType", 1, "$_mlir_origin_iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"Span.IteratorType", 1, "$_mlir_origin_iterable_origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type >]>]: <() -> ()>
    {
      ^block208v1():
        lit.struct_field () [] [name: builtin.string "_data", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<lit.interior_origin <kgen.param_decl_ref <"Span", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>, Known("element")> : lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Span", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block209v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Span.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block210v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true), Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block211v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block212v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block213v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block214v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block215v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block216v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Span.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block217v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Span.__eq__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Span.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block218v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "Span.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block219v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Span.write_repr_to"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Span.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterable"]: <() -> ()>
        {
          ^block220v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "Span.__iter__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier StringLiteral, mojito_symbol: builtin.string "StringLiteral", params: builtin.type kgen.generator <[kgen.string ], kgen.none , <[<"value", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringLiteral", 0>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Defaultable", "__module$std$builtin$floatable$FloatableRaising", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.string_literal", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"write_to", 1>, <"write_repr_to", 1>], [<"_from", [Type(<"StringLiteral._from", 0, "s">)], lit.struct <"StringLiteral" [Val(kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(mojito.meta_tuple <()>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, lit.struct <"ParameterList" []>) -> (kgen.string )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$collections$string$string$span$_get_kgen_string" []>)>, mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>, kgen.param_decl_ref <"StringLiteral._from", 0, "s"> : lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, mojito.param <lit.struct <"ParameterList" []> | Constant(Struct<"ParameterList" []>)>]> : kgen.string )]>>], [<"_from", kgen.generator <[lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>], kgen.none , <[<"s", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringLiteral._from", 0>]>, kgen.type <lit.struct <"StringLiteral" [Val(kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(mojito.meta_tuple <()>, lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, lit.struct <"ParameterList" []>) -> (kgen.string )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$collections$string$string$span$_get_kgen_string" []>)>, mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>, kgen.param_decl_ref <"StringLiteral._from", 0, "s"> : lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>]>, mojito.param <lit.struct <"ParameterList" []> | Constant(Struct<"ParameterList" []>)>]> : kgen.string )]>> : kgen.type >]>]: <() -> ()>
    {
      ^block221v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block222v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "StringLiteral.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block223v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block224v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block225v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block226v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block227v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block228v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block229v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "StringLiteral.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block230v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "StringLiteral.__init__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block231v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringLiteral.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringLiteral.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block232v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "StringLiteral.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block233v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "StringLiteral.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block234v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "StringLiteral.__fspath__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier StringSpan, mojito_symbol: builtin.string "StringSpan", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringSpan", 0>, Origin<"StringSpan", 1, true, Absent>, Origin<"StringSpan", 2, false, Some(<"StringSpan", 1, "$_mlir_origin_origin">)>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Defaultable", "Equatable", "__module$std$builtin$floatable$FloatableRaising", "Hashable", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "Writable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.string", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block235v1():
        lit.struct_field () [] [name: builtin.string "_data", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>), Origin<lit.interior_origin <kgen.param_decl_ref <"StringSpan", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"StringSpan", 0, "Immutable"> : kgen.type >, value: builtin.type lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <kgen.param_decl_ref <"StringSpan", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <kgen.param_decl_ref <"StringSpan", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>> : lit.origin <Known(false)>>]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block236v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "StringSpan.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block237v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block238v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block239v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block240v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block241v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block242v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block243v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "StringSpan.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block244v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "StringSpan.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block245v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "StringSpan.__eq__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "StringSpan.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block246v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "StringSpan.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block247v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringSpan.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringSpan.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block248v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "StringSpan.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block249v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "StringSpan.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block250v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "StringSpan.__fspath__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Tuple, mojito_symbol: builtin.string "Tuple", params: builtin.type kgen.generator <[lit.trait <"Movable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>), Val(kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>)]>], kgen.none , <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Type<"Tuple", 0, Absent, Absent>, Value<"Tuple", 1>]>, canonicalTrait: builtin.type lit.trait <"Comparable", "Copyable", "Defaultable", "Equatable", "Hashable", "ImplicitlyCopyable", "Deinitable", "Movable", "RegisterPassable", "Sized", "Writable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "Use `deinit_with()` to explicitly destroy a `Tuple` with non-`Deinitable` elements", mojito_struct_decl: mojito.struct_decl <"std.builtin.tuple", [[And<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Comparable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Equatable">>], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Defaultable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Equatable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Hashable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">], [Bool(true)], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">], [Bool(true)], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Writable">]], [<"__copyinit__", "Tuple.__copyinit__">, <"__deinit__", "Tuple.__deinit__">, <"__moveinit__", "Tuple.__moveinit__">], [<"concat", false>, <"consume_elements", false>, <"deinit_with", false>, <"reverse", false>], true, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block251v1():
        lit.struct_field () [] [name: builtin.string "storage", type: builtin.type kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 0, "__unsafe_is_trivially_copyable"> : lit.struct <"Bool" []>>, value: mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Copyable), true>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 1, "__unsafe_is_trivially_deinitable"> : lit.struct <"Bool" []>>, value: mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Deinitable), true>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 2, "__unsafe_is_trivially_movable"> : lit.struct <"Bool" []>>, value: mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Movable), true>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block252v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Tuple.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block253v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">, Bool(true), Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">]>]: <() -> ()>
        {
          ^block254v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">]>]: <() -> ()>
        {
          ^block255v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[And<Or<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">>, Eq<Expr(mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Copyable), true>), Value(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>)>>]>]: <() -> ()>
        {
          ^block256v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Or<Or<Or<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">>, Bool(true)>, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">>, Eq<Expr(mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Movable), true>), Value(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>)>>]>]: <() -> ()>
        {
          ^block257v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">, Eq<Expr(mojito.param_list_satisfies <kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Trivial(Deinitable), true>), Value(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>)>>]>]: <() -> ()>
        {
          ^block258v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block259v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Tuple.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Tuple.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Tuple.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Tuple.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Tuple.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Tuple.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block260v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Tuple.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block261v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Tuple.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Tuple.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block262v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Tuple.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block263v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "Tuple.__len__$ov$SelfRead"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block264v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Tuple.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Tuple.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier TypeList, mojito_symbol: builtin.string "TypeList", params: builtin.type kgen.generator <[lit.meta <lit.trait <"AnyType">>, kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>], kgen.none , <[<"Trait", Inferred, NotVararg, Absent>, <"values", PosOrKw, NotVararg, Absent>] {}>, [Value<"TypeList", 0>, Value<"TypeList", 1>]>, canonicalTrait: builtin.type lit.trait <"Sized", "TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.variadics", [[Bool(true)], [Bool(true)]], [], [], false, [], [<"__getitem_param__", [Type(<"TypeList.__getitem_param__", 0, "idx">)], kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, lit.struct <["_mlir_value": kgen.cast_from_builtin <lit.struct_extract <kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value"> : mojito.index > : kgen.simd <Known(1), Known(int)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.cast_from_builtin <lit.struct_extract <kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value"> : mojito.index > : kgen.simd <Known(1), Known(int)>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>)>>, <"_get_type_at_index", [Value(<"TypeList._get_type_at_index", 0, "idx">)], kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, lit.struct <["_mlir_value": kgen.cast_from_builtin <kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index > : kgen.simd <Known(1), Known(int)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.cast_from_builtin <kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index > : kgen.simd <Known(1), Known(int)>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>)>>, <"of", [Value(<"TypeList.of", 0, "Trait">), Type(<"TypeList.of", 1, "*Ts">)], lit.struct <"TypeList" [Val(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>), Val(kgen.param_decl_ref <"TypeList.of", 1, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>)]>>], [<"__getitem_param__", kgen.generator <[lit.struct <"SIMDLength" []>], kgen.none , <[<"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"TypeList.__getitem_param__", 0>]>, kgen.type <kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, lit.struct <["_mlir_value": kgen.cast_from_builtin <lit.struct_extract <kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value"> : mojito.index > : kgen.simd <Known(1), Known(int)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.cast_from_builtin <lit.struct_extract <kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value"> : mojito.index > : kgen.simd <Known(1), Known(int)>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>)>> : kgen.type >, <"_get_type_at_index", kgen.generator <[mojito.index ], kgen.none , <[<"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"TypeList._get_type_at_index", 0>]>, kgen.type <kgen.param <Expr(kgen.param_list_get <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, lit.struct <["_mlir_value": kgen.cast_from_builtin <kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index > : kgen.simd <Known(1), Known(int)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.cast_from_builtin <kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index > : kgen.simd <Known(1), Known(int)>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>> : kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>)>> : kgen.type >, <"of", kgen.generator <[lit.meta <lit.trait <"AnyType">>, lit.trait <"AnyType">, lit.struct <"TypeList" [Val(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>), Val(kgen.param_decl_ref <"TypeList.of", 1, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>)]>], kgen.none , <[<"Trait", Inferred, NotVararg, Absent>, <"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Value<"TypeList.of", 0>, Type<"TypeList.of", 1, Some(<"TypeList.of", 0, "Trait">), Absent>, Value<"TypeList.of", 2>]>, kgen.type <lit.struct <"TypeList" [Val(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>), Val(kgen.param_decl_ref <"TypeList.of", 1, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>)]>> : kgen.type >]>]: <() -> ()>
    {
      ^block265v1():
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"TypeList", 0, "_mlir_type"> : kgen.type >, value: builtin.type kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"TypeList", 1, "_raw_length"> : mojito.index >, value: kgen.cast_to_builtin <lit.struct_extract <kgen.param_list_size <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>>, "_mlir_value"> : kgen.simd <Known(1), Known(int)>> : mojito.index ]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"TypeList", 2, "length"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>>, value: kgen.param_list_size <kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block266v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "TypeList.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block267v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block268v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block269v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block270v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block271v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block272v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block273v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "TypeList.__len__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Walk, mojito_symbol: builtin.string "Walk", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>], kgen.none , <[<"m", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"Walk", 0>, Origin<"Walk", 1, true, Absent>, Origin<"Walk", 2, false, Some(<"Walk", 1, "$_mlir_origin_o">)>]>, canonicalTrait: builtin.type lit.trait <"Copyable", "Deinitable", "Stepper", "Walkable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"bound_iteration_own_origin", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block274v1():
        lit.struct_field () [] [name: builtin.string "left", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Walk", 0, "Element"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Walk", 1, "Iter"> : kgen.type >, value: builtin.type lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block275v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Walk.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block276v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block277v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block278v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block279v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block280v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block281v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Stepper"]: <() -> ()>
        {
          ^block282v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "Walk.__next__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Walkable"]: <() -> ()>
        {
          ^block283v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "Walk.__iter__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_collections_optional__OptionalIter, mojito_symbol: builtin.string "__module$std$collections$optional$_OptionalIter", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 0, "mut"> : lit.struct <"Bool" []>)>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$collections$optional$_OptionalIter", 0>, Origin<"__module$std$collections$optional$_OptionalIter", 1, true, Absent>, Type<"__module$std$collections$optional$_OptionalIter", 2, Absent, Absent>, Origin<"__module$std$collections$optional$_OptionalIter", 3, false, Some(<"__module$std$collections$optional$_OptionalIter", 1, "$_mlir_origin_origin">)>]>, canonicalTrait: builtin.type lit.trait <"__module$std$iter$Iterator">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.collections.optional", [[Conforms<Param(<"__module$std$collections$optional$_OptionalIter", 2, "T">), "Copyable">]], [], [], false, [<"bounds", 0>], [], []>]: <() -> ()>
    {
      ^block284v1():
        lit.struct_field () [] [name: builtin.string "src", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 0, "mut"> : lit.struct <"Bool" []>), Ty(lit.struct <"Optional" [Ty(kgen.param <Binder<<"__module$std$collections$optional$_OptionalIter", 2, "T"> ["AnyType"]; ; >>)]>), Origin<kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "index", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$collections$optional$_OptionalIter", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"__module$std$collections$optional$_OptionalIter", 2, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block285v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block286v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block287v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block288v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block289v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block290v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block291v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "__module$std$collections$optional$_OptionalIter.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "__module$std$collections$optional$_OptionalIter.bounds$ov$"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_collections_optional__OptionalOwnedIter, mojito_symbol: builtin.string "__module$std$collections$optional$_OptionalOwnedIter", params: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$collections$optional$_OptionalOwnedIter", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Deinitable", "__module$std$iter$Iterator", "Movable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "type '_OptionalOwnedIter' does not conform to 'Deinitable' and must be explicitly destroyed", mojito_struct_decl: mojito.struct_decl <"std.collections.optional", [[Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Deinitable">], [Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">], [Bool(true)]], [<"__deinit__", "__module$std$collections$optional$_OptionalOwnedIter.__deinit__">, <"__moveinit__", "__module$std$collections$optional$_OptionalOwnedIter.__moveinit__">], [], false, [<"bounds", 0>], [], []>]: <() -> ()>
    {
      ^block292v1():
        lit.struct_field () [] [name: builtin.string "data", type: builtin.type lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Binder<<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T"> ["AnyType"]; ; >>), Origin<lit.origin_union [] : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "index", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$collections$optional$_OptionalOwnedIter", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block293v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block294v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">, Bool(true)]>]: <() -> ()>
        {
          ^block295v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Deinitable">, Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">]>]: <() -> ()>
        {
          ^block296v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Or<Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">, Bool(true)>]>]: <() -> ()>
        {
          ^block297v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block298v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block299v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "__module$std$collections$optional$_OptionalOwnedIter.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "__module$std$collections$optional$_OptionalOwnedIter.bounds$ov$"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_StopIteration, mojito_symbol: builtin.string "__module$std$iter$StopIteration", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.iter", [[Bool(true)], [Bool(true)]], [], [], false, [<"write_to", 1>], [], []>]: <() -> ()>
    {
      ^block300v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block301v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "__module$std$iter$StopIteration.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block302v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block303v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block304v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block305v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block306v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block307v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block308v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$iter$StopIteration.write_repr_to"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$iter$StopIteration.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_span__SpanIter, mojito_symbol: builtin.string "__module$std$span$_SpanIter", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$span$_SpanIter", 0>, Origin<"__module$std$span$_SpanIter", 1, true, Absent>, Type<"__module$std$span$_SpanIter", 2, Absent, Absent>, Origin<"__module$std$span$_SpanIter", 3, false, Some(<"__module$std$span$_SpanIter", 1, "$_mlir_origin_origin">)>]>, canonicalTrait: builtin.type lit.trait <"Copyable", "__module$std$iter$Iterator", "Sized">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.span", [[Bool(true)], [Conforms<Param(<"__module$std$span$_SpanIter", 2, "T">), "Copyable">], [Bool(true)]], [<"__copyinit__", "__module$std$span$_SpanIter.__copyinit__">, <"__deinit__", "__module$std$span$_SpanIter.__deinit__">, <"__moveinit__", "__module$std$span$_SpanIter.__moveinit__">], [], false, [<"bounds", 0>], [<"IteratorType", [Value(<"__module$std$span$_SpanIter.IteratorType", 0, "iterable_mut">), Origin(<"__module$std$span$_SpanIter.IteratorType", 1, "$_mlir_origin_iterable_origin">), Origin(<"__module$std$span$_SpanIter.IteratorType", 2, "iterable_origin">)], lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_iterable_origin", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$span$_SpanIter.IteratorType", 0>, Origin<"__module$std$span$_SpanIter.IteratorType", 1, true, Absent>, Origin<"__module$std$span$_SpanIter.IteratorType", 2, false, Some(<"__module$std$span$_SpanIter.IteratorType", 1, "$_mlir_origin_iterable_origin">)>]>, kgen.type <lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>> : kgen.type >]>]: <() -> ()>
    {
      ^block309v1():
        lit.struct_field () [] [name: builtin.string "src", type: builtin.type lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "index", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$span$_SpanIter", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block310v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "__module$std$span$_SpanIter.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block311v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block312v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block313v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[And<Bool(true), Trivial<Copyable, Type(lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>>]>]: <() -> ()>
        {
          ^block314v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Bool(true), Trivial<Movable, Type(lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>>]>]: <() -> ()>
        {
          ^block315v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Bool(true), Trivial<Deinitable, Type(lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<kgen.param_decl_ref <"__module$std$span$_SpanIter", 3, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>>]>)>>]>]: <() -> ()>
        {
          ^block316v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block317v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "__module$std$span$_SpanIter.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block318v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "__module$std$span$_SpanIter.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "__module$std$span$_SpanIter.bounds$ov$"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_string_String, mojito_symbol: builtin.string "__module$std$string$String", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$floatable$FloatableRaising", "Hashable", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "Writable", "Writer">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.string", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [<"__copyinit__", "__module$std$string$String.__copyinit__">, <"__deinit__", "__module$std$string$String.__deinit__">, <"__moveinit__", "__module$std$string$String.__moveinit__">], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>, <"write", 1>], [], [<"_InteriorOrigin", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>], kgen.none , <[<"$mut_origin", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$string$String._InteriorOrigin", 0>, Origin<"__module$std$string$String._InteriorOrigin", 1, true, Absent>, Origin<"__module$std$string$String._InteriorOrigin", 2, false, Some(<"__module$std$string$String._InteriorOrigin", 1, "$_mlir_origin_origin">)>]>, lit.struct <[], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type ) -> (lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"Origin.__init__$ov$" []>)>, kgen.type <lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 1, "$_mlir_origin_origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>> : kgen.type ]> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<lit.interior_origin <kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, Known("bytes")> : lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>>]>>]>]: <() -> ()>
    {
      ^block319v1():
        lit.struct_field () [] [name: builtin.string "_ptr_or_data", type: builtin.type lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>), Origin<lit.origin_union [] : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_len_or_data", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_capacity_or_data", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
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
          ^block320v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "__module$std$string$String.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block321v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block322v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block323v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block324v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block325v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block326v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block327v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "__module$std$string$String.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block328v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "__module$std$string$String.__eq__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "__module$std$string$String.__ge__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "__module$std$string$String.__gt__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "__module$std$string$String.__le__$ov$String"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "__module$std$string$String.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "__module$std$string$String.__ne__$ov$String"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block329v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "__module$std$string$String.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block330v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "__module$std$string$String.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block331v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$string$String.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$string$String.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writer"]: <() -> ()>
        {
          ^block332v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write$ov$$u2A$Ts$Writable$ctv0", value: builtin.string "__module$std$string$String.write$ov$$u2A$Ts$Writable$ctv0"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_string$ov$StringSpan$$u24$mut$u5F$string$Bool", value: builtin.string "__module$std$string$String.write_string"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block333v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "__module$std$string$String.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block334v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "__module$std$string$String.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block335v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "__module$std$string$String.__fspath__"]: <() -> ()>
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier BagIter___init__, mojito_symbol: builtin.string "BagIter.__init__", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"left", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"m", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"BagIter", 0>, Origin<"BagIter", 1, true, Absent>, Origin<"BagIter", 2, false, Some(<"BagIter", 1, "$_mlir_origin_o">)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block336v1(r1_v60: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, r3_v61: kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !0:
        r2_v62 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r2_v62) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !2;
        pop.store (r1_v60, r2_v62) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !3;
        r0_v63 = pop.load (r2_v62) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !4;
        r4_v64 = kgen.struct_gep (r3_v61) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !5;
        pop.store (r0_v63, r4_v64) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !6;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier BagIter___next__, mojito_symbol: builtin.string "BagIter.__next__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"__module$std$iter$StopIteration" []>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Mut, ByrefError], <true, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, mojito_body: mojito.body <Some(15), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block337v1(r14_v65: kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !7:
        r15_v66 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>)> !8;
        r16_v67 = kgen.struct_gep (r14_v65) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !9;
        r0_v68 = pop.load (r16_v67) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !10;
        r1_v69 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !11;
        r2_v70 = mojito.literal_materialize (r1_v69) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !12;
        r3_v71 = kgen.struct_create (r2_v70) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !13;
        r4_v72 = kgen.call (r0_v68, r3_v71) [] [callee: kgen.func_symbol <"SIMD.__le__$ov$Self", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"Bool" []>)> !14;
        hlcf.if (r4_v72) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block338v1():
            r5_v81 = kgen.call () [] [callee: kgen.func_symbol <"__module$std$iter$StopIteration.__init__", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"__module$std$iter$StopIteration" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"__module$std$iter$StopIteration" []>)> !15;
            pop.store (r5_v81, r15_v66) [] []: <(lit.struct <"__module$std$iter$StopIteration" []>, kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()> !16;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block339v1():
            hlcf.yield () [] []: <() -> ()>
        } !17;
        r17_v73 = kgen.struct_gep (r14_v65) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !18;
        r6_v74 = mojito.pointer_convert (r17_v73) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !19;
        r7_v75 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !20;
        r8_v76 = mojito.literal_materialize (r7_v75) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !21;
        r9_v77 = kgen.struct_create (r8_v76) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !22;
        r11_v78 = kgen.call (r6_v74, r9_v77) [] [callee: kgen.func_symbol <"SIMD.__isub__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.none )> !23;
        r18_v79 = kgen.struct_gep (r14_v65) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !24;
        r12_v80 = pop.load (r18_v79) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !25;
        hlcf.return r12_v80
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier BagIter_copy, mojito_symbol: builtin.string "BagIter.copy", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <1: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block340v1(r3_v82: kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !26:
        r2_v83 = pop.load (r3_v82) [] []: <(kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>)> !27;
        hlcf.return r2_v83
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Bag___init__, mojito_symbol: builtin.string "Bag.__init__", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"m", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"Bag", 0>, Origin<"Bag", 1, true, Absent>, Origin<"Bag", 2, false, Some(<"Bag", 1, "$_mlir_origin_o">)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block341v1(r1_v84: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, r3_v85: kgen.pointer <lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !28:
        r2_v86 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !29;
        pop.stack_alloc_lifetime_start (r2_v86) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !30;
        pop.store (r1_v84, r2_v86) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !31;
        r0_v87 = pop.load (r2_v86) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !32;
        r4_v88 = kgen.struct_gep (r3_v85) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !33;
        pop.store (r0_v87, r4_v88) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !34;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Bag___iter__, mojito_symbol: builtin.string "Bag.__iter__", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Bag.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Bag.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, kgen.param_decl_ref <"Bag.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Bag.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Bag.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>, Known(0)>) -> (lit.struct <"BagIter" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Bag.__iter__", 0>, Origin<"Bag.__iter__", 1, true, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"BagIter" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block342v1(r2_v89: kgen.pointer <lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !35:
        r3_v90 = kgen.struct_gep (r2_v89) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !36;
        r0_v91 = pop.load (r3_v90) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !37;
        r4_v92 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>)> !38;
        pop.stack_alloc_lifetime_start (r4_v92) [] []: <(kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> ()> !39;
        r5_v93 = kgen.call (r0_v91, r4_v92) [] [callee: kgen.func_symbol <"BagIter.__init__", [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>] : kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.struct <"BagIter" [Val(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"BagIter", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"BagIter", 0, "m"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"left", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"m", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"BagIter", 0>, Origin<"BagIter", 1, true, Absent>, Origin<"BagIter", 2, false, Some(<"BagIter", 1, "$_mlir_origin_o">)>]>>, mojito_call: mojito.call <Absent, Absent, [<Some("o"), false, Absent>]>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.none )> !40;
        r1_v94 = pop.load (r4_v92) [] []: <(kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"BagIter" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>)> !41;
        pop.stack_alloc_lifetime_end (r4_v92) [] []: <(kgen.pointer <lit.struct <"BagIter" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> ()> !42;
        hlcf.return r1_v94
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Bag_copy, mojito_symbol: builtin.string "Bag.copy", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <1: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block343v1(r3_v95: kgen.pointer <lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !43:
        r2_v96 = pop.load (r3_v95) [] []: <(kgen.pointer <lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>)> !44;
        hlcf.return r2_v96
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Walk___init__, mojito_symbol: builtin.string "Walk.__init__", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"left", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"m", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"Walk", 0>, Origin<"Walk", 1, true, Absent>, Origin<"Walk", 2, false, Some(<"Walk", 1, "$_mlir_origin_o">)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block344v1(r1_v97: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, r3_v98: kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !45:
        r2_v99 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !46;
        pop.stack_alloc_lifetime_start (r2_v99) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !47;
        pop.store (r1_v97, r2_v99) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !48;
        r0_v100 = pop.load (r2_v99) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !49;
        r4_v101 = kgen.struct_gep (r3_v98) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !50;
        pop.store (r0_v100, r4_v101) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !51;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Walk___iter__, mojito_symbol: builtin.string "Walk.__iter__", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Walk.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Walk.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, kgen.param_decl_ref <"Walk.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Walk.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Walk.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>, Known(0)>) -> (lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Walk.__iter__", 0>, Origin<"Walk.__iter__", 1, true, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block345v1(r2_v102: kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !52:
        r0_v103 = mojito.pointer_convert (r2_v102) [] []: <(kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.ref <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !53;
        r1_v104 = kgen.call (r0_v103) [] [callee: kgen.func_symbol <"Walk.copy", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>)> !54;
        hlcf.return r1_v104
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Walk___next__, mojito_symbol: builtin.string "Walk.__next__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"__module$std$iter$StopIteration" []>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Mut, ByrefError], <true, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, mojito_body: mojito.body <Some(15), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block346v1(r14_v105: kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !55:
        r15_v106 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>)> !56;
        r16_v107 = kgen.struct_gep (r14_v105) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !57;
        r0_v108 = pop.load (r16_v107) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !58;
        r1_v109 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !59;
        r2_v110 = mojito.literal_materialize (r1_v109) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !60;
        r3_v111 = kgen.struct_create (r2_v110) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !61;
        r4_v112 = kgen.call (r0_v108, r3_v111) [] [callee: kgen.func_symbol <"SIMD.__le__$ov$Self", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"Bool" []>)> !62;
        hlcf.if (r4_v112) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block347v1():
            r5_v121 = kgen.call () [] [callee: kgen.func_symbol <"__module$std$iter$StopIteration.__init__", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"__module$std$iter$StopIteration" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"__module$std$iter$StopIteration" []>)> !63;
            pop.store (r5_v121, r15_v106) [] []: <(lit.struct <"__module$std$iter$StopIteration" []>, kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()> !64;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block348v1():
            hlcf.yield () [] []: <() -> ()>
        } !65;
        r17_v113 = kgen.struct_gep (r14_v105) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !66;
        r6_v114 = mojito.pointer_convert (r17_v113) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !67;
        r7_v115 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !68;
        r8_v116 = mojito.literal_materialize (r7_v115) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !69;
        r9_v117 = kgen.struct_create (r8_v116) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !70;
        r11_v118 = kgen.call (r6_v114, r9_v117) [] [callee: kgen.func_symbol <"SIMD.__isub__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.none )> !71;
        r18_v119 = kgen.struct_gep (r14_v105) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !72;
        r12_v120 = pop.load (r18_v119) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !73;
        hlcf.return r12_v120
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Walk_copy, mojito_symbol: builtin.string "Walk.copy", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <1: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block349v1(r3_v122: kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) !74:
        r2_v123 = pop.load (r3_v122) [] []: <(kgen.pointer <lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>) -> (lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>)> !75;
        hlcf.return r2_v123
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier count, mojito_symbol: builtin.string "count", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Walkable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"count", 0, Absent, Absent>]>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block350v1(r18_v124: kgen.pointer <kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, Known(0)>) !76:
        r19_v125 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, Known(0)>)> !77;
        r20_v126 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !78;
        r21_v127 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.param <Assoc<kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, "Element" []>>, Known(0)>)> !79;
        r0_v128 = mojito.pointer_convert (r18_v124) [] []: <(kgen.pointer <kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !80;
        r1_v129 = kgen.call_param (r0_v128) [] [callee: kgen.get_witness <kgen.type <kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>> : kgen.type , "Walkable", "__trait_dispatch.__iter__$ov$SelfRef"> : kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Walkable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Walkable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Iter" []>>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Walkable.__iter__", 0>, Origin<"Walkable.__iter__", 1, true, Absent>]>, mojito_call_param: mojito.call_param <true, false, Absent, false, Some(Imm), kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Walkable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Walkable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.none , <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Walkable.__iter__", 0>, Origin<"Walkable.__iter__", 1, true, Absent>]>, [Val(mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Simd<bool [Bool(false)]>)>), Origin<mojito.local_origin <391> : lit.origin <Known(false)>>], Absent, []>]: <(lit.ref <kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>)> !81;
        pop.stack_alloc_lifetime_start (r19_v125) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, Known(0)>) -> ()> !82;
        pop.store (r1_v129, r19_v125) [] []: <(kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, Known(0)>) -> ()> !83;
        r2_v130 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !84;
        r3_v131 = mojito.literal_materialize (r2_v130) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !85;
        r4_v132 = kgen.struct_create (r3_v131) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !86;
        pop.stack_alloc_lifetime_start (r20_v126) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !87;
        pop.store (r4_v132, r20_v126) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !88;
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block351v1():
            r5_v133 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !89;
            hlcf.if (r5_v133) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block352v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block353v1():
                pop.stack_alloc_lifetime_end (r20_v126) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !90;
                r23_v140 = mojito.pointer_convert (r19_v125) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, Known(0)>) -> (lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !91;
                r24_v141 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !92;
                r25_v142 = kgen.call_param (r23_v140) [] [callee: kgen.get_witness <kgen.type <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>> : kgen.type , "Deinitable", "__trait_dispatch.__deinit__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !93;
                pop.stack_alloc_lifetime_end (r19_v125) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, Known(0)>) -> ()> !94;
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            } !95;
            r22_v134 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>)> !96;
            lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Some(22)]>]: <() -> ()>
            {
              ^block354v1():
                r6_v143 = mojito.pointer_convert (r19_v125) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, Known(0)>) -> (lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !97;
                pop.stack_alloc_lifetime_start (r22_v134) [] []: <(kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()> !98;
                r9_v144, r7_v145 = kgen.call_param (r6_v143, r22_v134) [] [callee: kgen.get_witness <kgen.type <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>> : kgen.type , "Stepper", "__trait_dispatch.__next__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, <[Mut], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, CopyIteratorReference(Absent), true, Some(Mut), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.param <Assoc<kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, "Element" []>>)> !99;
                hlcf.if (r9_v144) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block355v1():
                    r26_v149 = mojito.pointer_convert (r19_v125) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, Known(0)>) -> (lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !100;
                    r27_v150 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !101;
                    r28_v151 = kgen.call_param (r26_v149) [] [callee: kgen.get_witness <kgen.type <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>> : kgen.type , "Deinitable", "__trait_dispatch.__deinit__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !102;
                    pop.stack_alloc_lifetime_end (r19_v125) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, Known(0)>) -> ()> !103;
                    pop.stack_alloc_lifetime_end (r22_v134) [] []: <(kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> ()> !104;
                    lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
                }
                
                {
                  ^block356v1():
                    hlcf.yield () [] []: <() -> ()>
                } !105;
                pop.stack_alloc_lifetime_start (r21_v127) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, "Element" []>>, Known(0)>) -> ()> !106;
                pop.store (r7_v145, r21_v127) [] []: <(kgen.param <Assoc<kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, "Element" []>>, kgen.pointer <kgen.param <Assoc<kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, "Element" []>>, Known(0)>) -> ()> !107;
                r29_v146 = mojito.pointer_convert (r21_v127) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, "Element" []>>, Known(0)>) -> (lit.ref <kgen.param <Assoc<kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, "Element" []>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !108;
                r30_v147 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !109;
                r31_v148 = kgen.call_param (r29_v146) [] [callee: kgen.get_witness <kgen.type <kgen.param <Assoc<kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, "Element" []>>> : kgen.type , "Deinitable", "__trait_dispatch.__deinit__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Assoc<kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, "Element" []>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !110;
                pop.stack_alloc_lifetime_end (r21_v127) [] []: <(kgen.pointer <kgen.param <Assoc<kgen.param <Assoc<kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, "Iter" []>>, "Element" []>>, Known(0)>) -> ()> !111;
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block357v1():
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block358v1():
                hlcf.unreachable () [] []: <() -> ()>
            }
            
            {
              ^block359v1():
                r11_v152 = pop.load (r20_v126) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !112;
                pop.stack_alloc_lifetime_end (r20_v126) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !113;
                hlcf.return r11_v152
            } !114;
            r12_v135 = mojito.pointer_convert (r20_v126) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !115;
            r13_v136 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !116;
            r14_v137 = mojito.literal_materialize (r13_v136) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !117;
            r15_v138 = kgen.struct_create (r14_v137) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !118;
            r17_v139 = kgen.call (r12_v135, r15_v138) [] [callee: kgen.func_symbol <"SIMD.__iadd__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.none )> !119;
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        } !120;
        hlcf.unreachable () [] []: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier bag_count, mojito_symbol: builtin.string "bag_count", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block360v1(r6_v153: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) !121:
        r7_v154 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !122;
        pop.stack_alloc_lifetime_start (r7_v154) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !123;
        pop.store (r6_v153, r7_v154) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !124;
        r8_v155 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !125;
        r9_v156 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, Known(0)>)> !126;
        r0_v157 = pop.load (r7_v154) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !127;
        pop.stack_alloc_lifetime_start (r8_v155) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !128;
        pop.store (r0_v157, r8_v155) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !129;
        r1_v158 = pop.load (r7_v154) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !130;
        r10_v159 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, Known(0)>)> !131;
        pop.stack_alloc_lifetime_start (r10_v159) [] []: <(kgen.pointer <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, Known(0)>) -> ()> !132;
        r11_v160 = kgen.call (r1_v158, r10_v159) [] [callee: kgen.func_symbol <"Bag.__init__", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>] : kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.struct <"Bag" [Val(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Bag", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Bag", 0, "m"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"m", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"Bag", 0>, Origin<"Bag", 1, true, Absent>, Origin<"Bag", 2, false, Some(<"Bag", 1, "$_mlir_origin_o">)>]>>, mojito_call: mojito.call <Absent, Absent, [<Some("o"), false, Absent>]>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, Known(0)>) -> (kgen.none )> !133;
        r2_v161 = pop.load (r10_v159) [] []: <(kgen.pointer <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, Known(0)>) -> (lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>)> !134;
        pop.stack_alloc_lifetime_end (r10_v159) [] []: <(kgen.pointer <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, Known(0)>) -> ()> !135;
        pop.stack_alloc_lifetime_start (r9_v156) [] []: <(kgen.pointer <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, Known(0)>) -> ()> !136;
        pop.store (r2_v161, r9_v156) [] []: <(lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, kgen.pointer <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, Known(0)>) -> ()> !137;
        r4_v162 = mojito.pointer_convert (r9_v156) [] []: <(kgen.pointer <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, Known(0)>) -> (lit.ref <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !138;
        r5_v163 = kgen.call (r4_v162) [] [callee: kgen.func_symbol <"count", [Ty(lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>)] : kgen.generator <[lit.trait <"Walkable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"count", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !139;
        pop.stack_alloc_lifetime_end (r9_v156) [] []: <(kgen.pointer <lit.struct <"Bag" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <395> : lit.origin <Known(true)>>, Origin<mojito.local_origin <395> : lit.origin <Known(true)>>]>, Known(0)>) -> ()> !140;
        pop.stack_alloc_lifetime_end (r8_v155) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !141;
        hlcf.return r5_v163
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier walk_count, mojito_symbol: builtin.string "walk_count", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block361v1(r6_v164: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) !142:
        r7_v165 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !143;
        pop.stack_alloc_lifetime_start (r7_v165) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !144;
        pop.store (r6_v164, r7_v165) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !145;
        r8_v166 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !146;
        r9_v167 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, Known(0)>)> !147;
        r0_v168 = pop.load (r7_v165) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !148;
        pop.stack_alloc_lifetime_start (r8_v166) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !149;
        pop.store (r0_v168, r8_v166) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !150;
        r1_v169 = pop.load (r7_v165) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !151;
        r10_v170 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, Known(0)>)> !152;
        pop.stack_alloc_lifetime_start (r10_v170) [] []: <(kgen.pointer <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, Known(0)>) -> ()> !153;
        r11_v171 = kgen.call (r1_v169, r10_v170) [] [callee: kgen.func_symbol <"Walk.__init__", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>] : kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, lit.struct <"Walk" [Val(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"Walk", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"Walk", 0, "m"> : lit.struct <"Bool" []>)>>]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"left", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"m", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"Walk", 0>, Origin<"Walk", 1, true, Absent>, Origin<"Walk", 2, false, Some(<"Walk", 1, "$_mlir_origin_o">)>]>>, mojito_call: mojito.call <Absent, Absent, [<Some("o"), false, Absent>]>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, Known(0)>) -> (kgen.none )> !154;
        r2_v172 = pop.load (r10_v170) [] []: <(kgen.pointer <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, Known(0)>) -> (lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>)> !155;
        pop.stack_alloc_lifetime_end (r10_v170) [] []: <(kgen.pointer <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, Known(0)>) -> ()> !156;
        pop.stack_alloc_lifetime_start (r9_v167) [] []: <(kgen.pointer <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, Known(0)>) -> ()> !157;
        pop.store (r2_v172, r9_v167) [] []: <(lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, kgen.pointer <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, Known(0)>) -> ()> !158;
        r4_v173 = mojito.pointer_convert (r9_v167) [] []: <(kgen.pointer <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, Known(0)>) -> (lit.ref <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !159;
        r5_v174 = kgen.call (r4_v173) [] [callee: kgen.func_symbol <"count", [Ty(lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>)] : kgen.generator <[lit.trait <"Walkable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"count", 0, "T"> ["Walkable"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"count", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !160;
        pop.stack_alloc_lifetime_end (r9_v167) [] []: <(kgen.pointer <lit.struct <"Walk" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<mojito.local_origin <398> : lit.origin <Known(true)>>, Origin<mojito.local_origin <398> : lit.origin <Known(true)>>]>, Known(0)>) -> ()> !161;
        pop.stack_alloc_lifetime_end (r8_v166) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()> !162;
        hlcf.return r5_v174
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier SIMD___iadd__, mojito_symbol: builtin.string "SIMD.__iadd__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier SIMD___isub__, mojito_symbol: builtin.string "SIMD.__isub__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier SIMD___le___ov_Self, mojito_symbol: builtin.string "SIMD.__le__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <3: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier __module_std_iter_StopIteration___init__, mojito_symbol: builtin.string "__module$std$iter$StopIteration.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"__module$std$iter$StopIteration" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"__module$std$iter$StopIteration" []>)>, mojito_fn_decl: mojito.fn_decl <false, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1, r3]]
!1 = @[name: "left", loc: (fused[fused<mojito.span <479, 483, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r2]]
!2 = @[fused[fused<mojito.span <479, 483, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!3 = @[fused[fused<mojito.span <479, 483, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!4 = @[fused[fused<mojito.span <479, 483, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <479, 483, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[fused<mojito.span <467, 483, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r4]]
!6 = @[fused[fused<mojito.span <467, 483, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!7 = @[fused[?]], [builtin_given_names = builtin.given_names [r14]]
!8 = @[fused[fused<mojito.span <552, 566, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r15]]
!9 = @[fused[fused<mojito.span <552, 561, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r16]]
!10 = @[fused[fused<mojito.span <552, 561, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <552, 561, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!11 = @[fused[fused<mojito.span <565, 566, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <565, 566, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!12 = @[fused[fused<mojito.span <565, 566, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <565, 566, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!13 = @[fused[fused<mojito.span <565, 566, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <565, 566, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!14 = @[fused[fused<mojito.span <552, 566, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <552, 566, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!15 = @[fused[fused<mojito.span <586, 601, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <586, 601, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!16 = @[fused[fused<mojito.span <552, 566, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!17 = @[fused[fused<mojito.span <552, 566, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!18 = @[fused[fused<mojito.span <610, 619, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r17]]
!19 = @[fused[fused<mojito.span <610, 619, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <610, 619, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!20 = @[fused[fused<mojito.span <623, 624, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <623, 624, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!21 = @[fused[fused<mojito.span <623, 624, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <623, 624, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!22 = @[fused[fused<mojito.span <623, 624, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <623, 624, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!23 = @[fused[fused<mojito.span <610, 619, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <610, 619, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!24 = @[fused[fused<mojito.span <640, 649, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r18]]
!25 = @[fused[fused<mojito.span <640, 649, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <640, 649, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!26 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!27 = @[fused[fused<mojito.span <296, 649, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r2]]
!28 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1, r3]]
!29 = @[name: "n", loc: (fused[fused<mojito.span <820, 821, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r2]]
!30 = @[fused[fused<mojito.span <820, 821, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!31 = @[fused[fused<mojito.span <820, 821, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!32 = @[fused[fused<mojito.span <820, 821, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <820, 821, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!33 = @[fused[fused<mojito.span <811, 821, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r4]]
!34 = @[fused[fused<mojito.span <811, 821, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!35 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!36 = @[fused[fused<mojito.span <895, 901, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r3]]
!37 = @[fused[fused<mojito.span <895, 901, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <895, 901, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!38 = @[fused[fused<mojito.span <879, 902, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <879, 902, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!39 = @[fused[fused<mojito.span <879, 902, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!40 = @[fused[fused<mojito.span <879, 902, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <879, 902, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!41 = @[fused[fused<mojito.span <879, 902, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <879, 902, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!42 = @[fused[fused<mojito.span <879, 902, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!43 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!44 = @[fused[fused<mojito.span <652, 902, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r2]]
!45 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1, r3]]
!46 = @[name: "left", loc: (fused[fused<mojito.span <1126, 1130, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r2]]
!47 = @[fused[fused<mojito.span <1126, 1130, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!48 = @[fused[fused<mojito.span <1126, 1130, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!49 = @[fused[fused<mojito.span <1126, 1130, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1126, 1130, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!50 = @[fused[fused<mojito.span <1114, 1130, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r4]]
!51 = @[fused[fused<mojito.span <1114, 1130, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!52 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!53 = @[fused[fused<mojito.span <1188, 1192, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1188, 1192, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!54 = @[fused[fused<mojito.span <1188, 1199, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1188, 1199, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!55 = @[fused[?]], [builtin_given_names = builtin.given_names [r14]]
!56 = @[fused[fused<mojito.span <1268, 1282, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r15]]
!57 = @[fused[fused<mojito.span <1268, 1277, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r16]]
!58 = @[fused[fused<mojito.span <1268, 1277, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1268, 1277, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!59 = @[fused[fused<mojito.span <1281, 1282, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1281, 1282, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!60 = @[fused[fused<mojito.span <1281, 1282, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1281, 1282, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!61 = @[fused[fused<mojito.span <1281, 1282, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1281, 1282, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!62 = @[fused[fused<mojito.span <1268, 1282, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1268, 1282, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!63 = @[fused[fused<mojito.span <1302, 1317, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1302, 1317, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!64 = @[fused[fused<mojito.span <1268, 1282, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!65 = @[fused[fused<mojito.span <1268, 1282, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!66 = @[fused[fused<mojito.span <1326, 1335, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r17]]
!67 = @[fused[fused<mojito.span <1326, 1335, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1326, 1335, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!68 = @[fused[fused<mojito.span <1339, 1340, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1339, 1340, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!69 = @[fused[fused<mojito.span <1339, 1340, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1339, 1340, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!70 = @[fused[fused<mojito.span <1339, 1340, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1339, 1340, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!71 = @[fused[fused<mojito.span <1326, 1335, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1326, 1335, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!72 = @[fused[fused<mojito.span <1356, 1365, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r18]]
!73 = @[fused[fused<mojito.span <1356, 1365, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1356, 1365, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!74 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!75 = @[fused[fused<mojito.span <905, 1365, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r2]]
!76 = @[fused[?]], [builtin_given_names = builtin.given_names [r18]]
!77 = @[name: "it", loc: (fused[fused<mojito.span <1444, 1456, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r19]]
!78 = @[name: "total", loc: (fused[fused<mojito.span <1473, 1474, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r20]]
!79 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r21]]
!80 = @[fused[fused<mojito.span <1444, 1445, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1444, 1445, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!81 = @[fused[fused<mojito.span <1444, 1456, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1444, 1456, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!82 = @[fused[fused<mojito.span <1444, 1456, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!83 = @[fused[fused<mojito.span <1444, 1456, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!84 = @[fused[fused<mojito.span <1473, 1474, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1473, 1474, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!85 = @[fused[fused<mojito.span <1473, 1474, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1473, 1474, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!86 = @[fused[fused<mojito.span <1473, 1474, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1473, 1474, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!87 = @[fused[fused<mojito.span <1473, 1474, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!88 = @[fused[fused<mojito.span <1473, 1474, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!89 = @[fused[fused<mojito.span <1485, 1489, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1485, 1489, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!90 = @[fused[fused<mojito.span <1485, 1489, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!91 = @[fused[fused<mojito.span <1485, 1489, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r23]]
!92 = @[fused[fused<mojito.span <1485, 1489, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r24]]
!93 = @[fused[fused<mojito.span <1485, 1489, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r25]]
!94 = @[fused[fused<mojito.span <1485, 1489, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!95 = @[fused[fused<mojito.span <1485, 1489, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!96 = @[fused[fused<mojito.span <1499, 1574, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r22]]
!97 = @[fused[fused<mojito.span <1520, 1522, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1520, 1522, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!98 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!99 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9, r7]]
!100 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r26]]
!101 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r27]]
!102 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r28]]
!103 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!104 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!105 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!106 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!107 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!108 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r29]]
!109 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r30]]
!110 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r31]]
!111 = @[fused[fused<mojito.span <1520, 1533, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!112 = @[fused[fused<mojito.span <1569, 1574, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1569, 1574, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!113 = @[fused[fused<mojito.span <1569, 1574, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!114 = @[fused[fused<mojito.span <1499, 1574, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!115 = @[fused[fused<mojito.span <1583, 1588, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1583, 1588, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!116 = @[fused[fused<mojito.span <1592, 1593, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1592, 1593, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
!117 = @[fused[fused<mojito.span <1592, 1593, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1592, 1593, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
!118 = @[fused[fused<mojito.span <1592, 1593, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1592, 1593, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r15]]
!119 = @[fused[fused<mojito.span <1583, 1588, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1583, 1588, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!120 = @[fused[fused<mojito.span <1475, 1593, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!121 = @[fused[?]], [builtin_given_names = builtin.given_names [r6]]
!122 = @[name: "x", loc: (fused[fused<mojito.span <1640, 1641, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r7]]
!123 = @[fused[fused<mojito.span <1640, 1641, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!124 = @[fused[fused<mojito.span <1640, 1641, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!125 = @[name: "src", loc: (fused[fused<mojito.span <1640, 1641, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r8]]
!126 = @[name: "b", loc: (fused[fused<mojito.span <1654, 1676, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r9]]
!127 = @[fused[fused<mojito.span <1640, 1641, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1640, 1641, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!128 = @[fused[fused<mojito.span <1640, 1641, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!129 = @[fused[fused<mojito.span <1640, 1641, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!130 = @[fused[fused<mojito.span <1674, 1675, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1674, 1675, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!131 = @[fused[fused<mojito.span <1654, 1676, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1654, 1676, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!132 = @[fused[fused<mojito.span <1654, 1676, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!133 = @[fused[fused<mojito.span <1654, 1676, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1654, 1676, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!134 = @[fused[fused<mojito.span <1654, 1676, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1654, 1676, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!135 = @[fused[fused<mojito.span <1654, 1676, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!136 = @[fused[fused<mojito.span <1654, 1676, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!137 = @[fused[fused<mojito.span <1654, 1676, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!138 = @[fused[fused<mojito.span <1694, 1695, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1694, 1695, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!139 = @[fused[fused<mojito.span <1688, 1696, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1688, 1696, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!140 = @[fused[fused<mojito.span <1688, 1696, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!141 = @[fused[fused<mojito.span <1688, 1696, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!142 = @[fused[?]], [builtin_given_names = builtin.given_names [r6]]
!143 = @[name: "x", loc: (fused[fused<mojito.span <1744, 1745, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r7]]
!144 = @[fused[fused<mojito.span <1744, 1745, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!145 = @[fused[fused<mojito.span <1744, 1745, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!146 = @[name: "src", loc: (fused[fused<mojito.span <1744, 1745, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r8]]
!147 = @[name: "w", loc: (fused[fused<mojito.span <1758, 1781, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r9]]
!148 = @[fused[fused<mojito.span <1744, 1745, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1744, 1745, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!149 = @[fused[fused<mojito.span <1744, 1745, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!150 = @[fused[fused<mojito.span <1744, 1745, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!151 = @[fused[fused<mojito.span <1779, 1780, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1779, 1780, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!152 = @[fused[fused<mojito.span <1758, 1781, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1758, 1781, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!153 = @[fused[fused<mojito.span <1758, 1781, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!154 = @[fused[fused<mojito.span <1758, 1781, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1758, 1781, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!155 = @[fused[fused<mojito.span <1758, 1781, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1758, 1781, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!156 = @[fused[fused<mojito.span <1758, 1781, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!157 = @[fused[fused<mojito.span <1758, 1781, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!158 = @[fused[fused<mojito.span <1758, 1781, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!159 = @[fused[fused<mojito.span <1799, 1800, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1799, 1800, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!160 = @[fused[fused<mojito.span <1793, 1801, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0], fused<mojito.span <1793, 1801, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!161 = @[fused[fused<mojito.span <1793, 1801, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
!162 = @[fused[fused<mojito.span <1793, 1801, Absent>>["bound_iteration_own_origin.mojo": line: 0, column: 0]]], []
