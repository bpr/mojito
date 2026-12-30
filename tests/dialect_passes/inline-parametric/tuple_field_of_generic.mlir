builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Absable, mojito_symbol: builtin.string "Absable", params: builtin.type kgen.generator <[lit.trait <"Absable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Absable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___abs___ov_, mojito_symbol: builtin.string "__trait_dispatch.__abs__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__abs__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block3v1(v0: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Boolable, mojito_symbol: builtin.string "Boolable", params: builtin.type kgen.generator <[lit.trait <"Boolable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Boolable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block4v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___bool___ov_, mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__bool__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block5v1(v1: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Comparable, mojito_symbol: builtin.string "Comparable", params: builtin.type kgen.generator <[lit.trait <"Comparable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Comparable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Equatable"]>]: <() -> ()>
    {
      ^block6v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___lt___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__lt__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block7v1(v2: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v3: lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___gt___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__gt__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block8v1(v4: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v5: lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___le___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__le__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block9v1(v6: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v7: lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___ge___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"rhs", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__ge__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block10v1(v8: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v9: lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>):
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
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___eq___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", Pos, NotVararg, Absent>, <"other", Pos, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__eq__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block14v1(v11: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v12: lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___ne___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", Pos, NotVararg, Absent>, <"other", Pos, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, sourceName: builtin.string "__ne__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block15v1(v13: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v14: lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Floatable, mojito_symbol: builtin.string "Floatable", params: builtin.type kgen.generator <[lit.trait <"Floatable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Floatable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block16v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___float___ov_, mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(float64)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(float64)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, sourceName: builtin.string "__float__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block17v1(v15: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Hashable, mojito_symbol: builtin.string "Hashable", params: builtin.type kgen.generator <[lit.trait <"Hashable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Hashable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block18v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___hash___ov_Some_u5B__u5F__u5F_module_u24_std_u24_hash_u24_hasher_u24_Hasher_u5D___u5F__u5F_module_u24_std_u24_hash_u24_hasher_u24_Hasher, mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"__module$std$hash$hasher$Hasher">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Hashable.__hash__", 0, "Some[__module$std$hash$hasher$Hasher]"> ["__module$std$hash$hasher$Hasher"]; ; >>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Mut], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"hasher", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[__module$std$hash$hasher$Hasher]", Inferred, NotVararg, Absent>] {}>, [Type<"Hashable.__hash__", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Hashable.__hash__", 0, "Some[__module$std$hash$hasher$Hasher]"> ["__module$std$hash$hasher$Hasher"]; ; >>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "__hash__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block19v1(v16: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v17: lit.ref <kgen.param <Binder<<"Hashable.__hash__", 0, "Some[__module$std$hash$hasher$Hasher]"> ["__module$std$hash$hasher$Hasher"]; ; >>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Indexer, mojito_symbol: builtin.string "Indexer", params: builtin.type kgen.generator <[lit.trait <"Indexer">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Indexer", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block20v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___mlir_index___ov_, mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (mojito.index )>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (mojito.index )>, sourceName: builtin.string "__mlir_index__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block21v1(v18: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Intable, mojito_symbol: builtin.string "Intable", params: builtin.type kgen.generator <[lit.trait <"Intable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Intable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block22v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___int___ov_, mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, sourceName: builtin.string "__int__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block23v1(v19: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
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
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___round___ov_, mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__round__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block26v1(v20: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___round___ov_Int, mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$Int", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.param <SelfType>)>, <[Unspelled, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"ndigits", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__round__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block27v1(v21: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v22: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Sized, mojito_symbol: builtin.string "Sized", params: builtin.type kgen.generator <[lit.trait <"Sized">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Sized", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block28v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___len___ov_SelfRead, mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, sourceName: builtin.string "__len__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block29v1(v23: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier TrivialRegisterPassable, mojito_symbol: builtin.string "TrivialRegisterPassable", params: builtin.type kgen.generator <[lit.trait <"TrivialRegisterPassable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"TrivialRegisterPassable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable", "ImplicitlyCopyable", "Movable", "RegisterPassable"]>]: <() -> ()>
    {
      ^block30v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Writable, mojito_symbol: builtin.string "Writable", params: builtin.type kgen.generator <[lit.trait <"Writable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Writable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block31v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_to_ov_Some_u5B_Writer_u5D__Writer, mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Writer">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_to", 0, "Some[Writer]"> ["Writer"]; ; >>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Mut], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"writer", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[Writer]", Inferred, NotVararg, Absent>] {}>, [Type<"Writable.write_to", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_to", 0, "Some[Writer]"> ["Writer"]; ; >>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "write_to", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block32v1(v24: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v25: lit.ref <kgen.param <Binder<<"Writable.write_to", 0, "Some[Writer]"> ["Writer"]; ; >>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_repr_to_ov_Some_u5B_Writer_u5D__Writer, mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Writer">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_repr_to", 0, "Some[Writer]"> ["Writer"]; ; >>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Mut], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"writer", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[Writer]", Inferred, NotVararg, Absent>] {}>, [Type<"Writable.write_repr_to", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"Writable.write_repr_to", 0, "Some[Writer]"> ["Writer"]; ; >>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "write_repr_to", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block33v1(v26: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v27: lit.ref <kgen.param <Binder<<"Writable.write_repr_to", 0, "Some[Writer]"> ["Writer"]; ; >>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Writer, mojito_symbol: builtin.string "Writer", params: builtin.type kgen.generator <[lit.trait <"Writer">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Writer", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block34v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_string_ov_StringSpan__u24_mut_u5F_string_Bool, mojito_symbol: builtin.string "__trait_dispatch.write_string$ov$StringSpan$$u24$mut$u5F$string$Bool", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>), Origin<Binder(2), Origin>, Origin<Binder(2), Origin>]>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"string", PosOrKw, NotVararg, Absent>] {}>>, <[<"$mut_string", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_string", Inferred, NotVararg, Absent>, <"$origin_string", Inferred, NotVararg, Absent>] {}>, [Value<"Writer.write_string", 0>, Origin<"Writer.write_string", 1, 1, true, Absent>, Origin<"Writer.write_string", 2, 2, false, Some(1)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>), Origin<Binder(2), Origin>, Origin<Binder(2), Origin>]>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "write_string", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block35v1(v28: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, v29: lit.ref <lit.struct <"StringSpan" [Val(kgen.param_decl_ref <"Writer.write_string", 0, "$mut_string"> : lit.struct <"Bool" []>), Origin<Binder(2), Origin>, Origin<Binder(2), Origin>]>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_write_ov__u2A_Ts_Writable_ctv0, mojito_symbol: builtin.string "__trait_dispatch.write$ov$$u2A$Ts$Writable$ctv0", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Writable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Writable"])>), Val(kgen.param_decl_ref <"Writer.write", 0, "Ts"> : kgen.param_list <lit.trait <"Writable">>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, kgen.param <Binder<<"Writer.write", 0, "*Ts"> ["Writable"]; ; >>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"", PosOrKw, PosVararg, Absent>] {}>>, <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Type<"Writer.write", 0, Absent, Absent>, Value<"Writer.write", 1>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, kgen.param <Binder<<"Writer.write", 0, "*Ts"> ["Writable"]; ; >>) -> (kgen.none )>, sourceName: builtin.string "write", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block36v1(v30: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, v31: kgen.param <Binder<<"Writer.write", 0, "*Ts"> ["Writable"]; ; >>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_enum_like_EnumLike, mojito_symbol: builtin.string "__module$std$builtin$enum$like$EnumLike", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$enum$like$EnumLike">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$enum$like$EnumLike", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["__module$std$builtin$enum$like$SumType"]>]: <() -> ()>
    {
      ^block37v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_enum_like_SumType, mojito_symbol: builtin.string "__module$std$builtin$enum$like$SumType", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$enum$like$SumType">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$enum$like$SumType", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block38v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__get_sum_discriminant_ov_, mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, sourceName: builtin.string "_get_sum_discriminant", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block39v1(v32: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_enum_like_UnionLike, mojito_symbol: builtin.string "__module$std$builtin$enum$like$UnionLike", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$enum$like$UnionLike">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$enum$like$UnionLike", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["__module$std$builtin$enum$like$SumType"]>]: <() -> ()>
    {
      ^block40v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__unsafe_get_union_payload_ov__ct_id, mojito_symbol: builtin.string "__trait_dispatch._unsafe_get_union_payload$ov$$ct$id", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.param <Expr(mojito.param <lit.trait <"AnyType"> | ListGet<mojito.param <kgen.param_list <lit.trait <"AnyType">> | TypeMember<mojito.param <kgen.type  | TypeShape(kgen.param <SelfType>)>, "_union_case_types" []>>, kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 2, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>>)>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>, <"id", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 0>, Origin<"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 1, 1, true, Absent>, Value<"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 2>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.param <Expr(mojito.param <lit.trait <"AnyType"> | ListGet<mojito.param <kgen.param_list <lit.trait <"AnyType">> | TypeMember<mojito.param <kgen.type  | TypeShape(kgen.param <SelfType>)>, "_union_case_types" []>>, kgen.param_decl_ref <"__module$std$builtin$enum$like$UnionLike._unsafe_get_union_payload", 2, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>>)>)>, sourceName: builtin.string "_unsafe_get_union_payload", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block41v1(v33: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_floatable_FloatableRaising, mojito_symbol: builtin.string "__module$std$builtin$floatable$FloatableRaising", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$floatable$FloatableRaising">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$floatable$FloatableRaising", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block42v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___float___ov_, mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(float64)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(float64)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, sourceName: builtin.string "__float__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block43v1(v34: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_int_IntableRaising, mojito_symbol: builtin.string "__module$std$builtin$int$IntableRaising", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$int$IntableRaising">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$int$IntableRaising", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block44v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___int___ov_, mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, sourceName: builtin.string "__int__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block45v1(v35: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_int__FromInt, mojito_symbol: builtin.string "__module$std$builtin$int$_FromInt", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$int$_FromInt">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$int$_FromInt", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block46v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___init___ov_Int_kw_from_int, mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$Int$kw$from_int", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.none )>, <[ByrefResult, Unspelled], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"from_int", Kw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.none )>, sourceName: builtin.string "__init__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block47v1(v36: kgen.param <SelfType>, v37: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_hash_hasher_Hasher, mojito_symbol: builtin.string "__module$std$hash$hasher$Hasher", params: builtin.type kgen.generator <[lit.trait <"__module$std$hash$hasher$Hasher">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$hash$hasher$Hasher", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block48v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___init___ov_, mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, sourceName: builtin.string "__init__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block49v1(v38: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__update_with_bytes_ov_Span__u24_mut_u5F_data_Bool_UInt8, mojito_symbol: builtin.string "__trait_dispatch._update_with_bytes$ov$Span$$u24$mut$u5F$data$Bool$UInt8", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>), Origin<Binder(2), Origin>, Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(uint8)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Binder(2), Origin>]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"data", PosOrKw, NotVararg, Absent>] {}>>, <[<"$mut_data", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_data", Inferred, NotVararg, Absent>, <"$origin_data", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$hash$hasher$Hasher._update_with_bytes", 0>, Origin<"__module$std$hash$hasher$Hasher._update_with_bytes", 1, 1, true, Absent>, Origin<"__module$std$hash$hasher$Hasher._update_with_bytes", 2, 2, false, Some(1)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>), Origin<Binder(2), Origin>, Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(uint8)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Binder(2), Origin>]>) -> (kgen.none )>, sourceName: builtin.string "_update_with_bytes", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block50v1(v39: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, v40: lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_bytes", 0, "$mut_data"> : lit.struct <"Bool" []>), Origin<Binder(2), Origin>, Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(uint8)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Binder(2), Origin>]>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch__update_with_simd_ov_SIMD__dtype_value___length_value_, mojito_symbol: builtin.string "__trait_dispatch._update_with_simd$ov$SIMD$$dtype$value$$$length$value$", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 0, "$dtype_value"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 1, "$length_value"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"value", PosOrKw, NotVararg, Absent>] {}>>, <[<"$dtype_value", Inferred, NotVararg, Absent>, <"$length_value", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$hash$hasher$Hasher._update_with_simd", 0>, Value<"__module$std$hash$hasher$Hasher._update_with_simd", 1>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 0, "$dtype_value"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 1, "$length_value"> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, sourceName: builtin.string "_update_with_simd", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block51v1(v41: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, v42: lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 0, "$dtype_value"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"__module$std$hash$hasher$Hasher._update_with_simd", 1, "$length_value"> : lit.struct <"SIMDLength" []>)]>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_update_ov_Some_u5B_Hashable_u5D__Hashable, mojito_symbol: builtin.string "__trait_dispatch.update$ov$Some$u5B$Hashable$u5D$$Hashable", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Hashable">], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <Binder<<"__module$std$hash$hasher$Hasher.update", 0, "Some[Hashable]"> ["Hashable"]; ; >>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"value", PosOrKw, NotVararg, Absent>] {}>>, <[<"Some[Hashable]", Inferred, NotVararg, Absent>] {}>, [Type<"__module$std$hash$hasher$Hasher.update", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <Binder<<"__module$std$hash$hasher$Hasher.update", 0, "Some[Hashable]"> ["Hashable"]; ; >>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "update", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block52v1(v43: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, v44: lit.ref <kgen.param <Binder<<"__module$std$hash$hasher$Hasher.update", 0, "Some[Hashable]"> ["Hashable"]; ; >>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_finish_ov_, mojito_symbol: builtin.string "__trait_dispatch.finish$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(uint64)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(uint64)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, sourceName: builtin.string "finish", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block53v1(v45: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_Iterable, mojito_symbol: builtin.string "__module$std$iter$Iterable", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$Iterable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block54v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___iter___ov_SelfRef, mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>), Origin<Binder(1), Origin>, Origin<Binder(1), Origin>]>>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"__module$std$iter$Iterable.__iter__", 0>, Origin<"__module$std$iter$Iterable.__iter__", 1, 1, true, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorType" [Val(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"__module$std$iter$Iterable.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>), Origin<Binder(1), Origin>, Origin<Binder(1), Origin>]>>)>, sourceName: builtin.string "__iter__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block55v1(v46: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_IterableOwned, mojito_symbol: builtin.string "__module$std$iter$IterableOwned", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$IterableOwned">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$IterableOwned", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block56v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___iter___ov_SelfVar, mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfVar", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorOwnedType" []>>)>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "IteratorOwnedType" []>>)>, sourceName: builtin.string "__iter__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block57v1(v47: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_Iterator, mojito_symbol: builtin.string "__module$std$iter$Iterator", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterator">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$Iterator", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable", "Movable"]>]: <() -> ()>
    {
      ^block58v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___next___ov_, mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, <[Mut], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, sourceName: builtin.string "__next__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block59v1(v48: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_bounds_ov_, mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>)]>)>, sourceName: builtin.string "bounds", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block60v1(v49: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_math_math_CeilDivable, mojito_symbol: builtin.string "__module$std$math$math$CeilDivable", params: builtin.type kgen.generator <[lit.trait <"__module$std$math$math$CeilDivable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$math$math$CeilDivable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block61v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___ceildiv___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__ceildiv__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"denominator", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__ceildiv__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block62v1(v50: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v51: lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_math_math_Ceilable, mojito_symbol: builtin.string "__module$std$math$math$Ceilable", params: builtin.type kgen.generator <[lit.trait <"__module$std$math$math$Ceilable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$math$math$Ceilable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block63v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___ceil___ov_, mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__ceil__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block64v1(v52: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_math_math_DivModable, mojito_symbol: builtin.string "__module$std$math$math$DivModable", params: builtin.type kgen.generator <[lit.trait <"__module$std$math$math$DivModable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$math$math$DivModable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["ImplicitlyCopyable"]>]: <() -> ()>
    {
      ^block65v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___divmod___ov_Self, mojito_symbol: builtin.string "__trait_dispatch.__divmod__$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(kgen.param <SelfType>), Ty(kgen.param <SelfType>)]>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"denominator", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(kgen.param <SelfType>), Ty(kgen.param <SelfType>)]>)>, sourceName: builtin.string "__divmod__", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block66v1(v53: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v54: lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_math_math_Floorable, mojito_symbol: builtin.string "__module$std$math$math$Floorable", params: builtin.type kgen.generator <[lit.trait <"__module$std$math$math$Floorable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$math$math$Floorable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block67v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___floor___ov_, mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__floor__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block68v1(v55: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_math_math_Truncable, mojito_symbol: builtin.string "__module$std$math$math$Truncable", params: builtin.type kgen.generator <[lit.trait <"__module$std$math$math$Truncable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$math$math$Truncable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block69v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___trunc___ov_, mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, sourceName: builtin.string "__trunc__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block70v1(v56: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_string_PathLike, mojito_symbol: builtin.string "__module$std$string$PathLike", params: builtin.type kgen.generator <[lit.trait <"__module$std$string$PathLike">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$string$PathLike", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block71v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___fspath___ov_, mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"__module$std$string$String" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"__module$std$string$String" []>)>, sourceName: builtin.string "__fspath__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block72v1(v57: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Keeper, mojito_symbol: builtin.string "Keeper", params: builtin.type kgen.generator <[lit.trait <"ImplicitlyCopyable", "Deinitable">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Keeper", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"tuple_field_of_generic", [[Bool(true)]], [<"__deinit__", "Keeper.__deinit__">, <"__moveinit__", "Keeper.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block73v1():
        lit.struct_field () [] [name: builtin.string "pair", type: builtin.type lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block74v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block75v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block76v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block77v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Bool(true), Trivial<Movable, Type(lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>)>>]>]: <() -> ()>
        {
          ^block78v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Bool(true), Trivial<Deinitable, Type(lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>)>>]>]: <() -> ()>
        {
          ^block79v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier AddressSpace, mojito_symbol: builtin.string "AddressSpace", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"__module$std$builtin$enum$like$EnumLike", "Equatable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.memory.address_space", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block80v1():
        lit.struct_field () [] [name: builtin.string "_value", type: builtin.type lit.struct <"SIMDLength" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 0, "BUFFER_RESOURCE"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(8))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>)]> | Constant(IntLiteral("8"))>]>>>>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(8))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>)]> | Constant(IntLiteral("8"))>]>>>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 1, "CONSTANT"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(4))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]> | Constant(IntLiteral("4"))>]>>>>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(4))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]> | Constant(IntLiteral("4"))>]>>>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 2, "GENERIC"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 3, "GLOBAL"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 4, "LOCAL"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(5))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>)]> | Constant(IntLiteral("5"))>]>>>>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(5))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>)]> | Constant(IntLiteral("5"))>]>>>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 5, "SHARED"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(3))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]>>>>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(3))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]>>>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 6, "SHARED_CLUSTER"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(7))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("7"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("7"))>)]> | Constant(IntLiteral("7"))>]>>>>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(7))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("7"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("7"))>)]> | Constant(IntLiteral("7"))>]>>>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 7, "_enum_is_exhaustive"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 8, "_sum_case_names"> : mojito.meta_tuple <(kgen.string , kgen.string , kgen.string , kgen.string , kgen.string , kgen.string , kgen.string )>>, value: mojito.param <mojito.meta_tuple <(kgen.string , kgen.string , kgen.string , kgen.string , kgen.string , kgen.string , kgen.string )> | Constant(Tuple[KgenString("generic"), KgenString("global"), KgenString("shared"), KgenString("constant"), KgenString("local"), KgenString("shared_cluster"), KgenString("buffer_resource")])>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 9, "buffer_resource"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(8))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>)]> | Constant(IntLiteral("8"))>]>>>>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(8))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("8"))>)]> | Constant(IntLiteral("8"))>]>>>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 10, "constant"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(4))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]> | Constant(IntLiteral("4"))>]>>>>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(4))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("4"))>)]> | Constant(IntLiteral("4"))>]>>>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 11, "generic"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 12, "global"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 13, "local"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(5))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>)]> | Constant(IntLiteral("5"))>]>>>>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(5))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("5"))>)]> | Constant(IntLiteral("5"))>]>>>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 14, "shared"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(3))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]>>>>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(3))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]>>>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"AddressSpace", 15, "shared_cluster"> : lit.struct <"AddressSpace" []>>, value: mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(7))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("7"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("7"))>)]> | Constant(IntLiteral("7"))>]>>>>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | StructValue<["_mlir_value": mojito.param <mojito.index  | Constant(Index(7))>], mojito.param <lit.struct <"SIMDLength" []> | Apply<"SIMDLength.__init__$ov$IntLiteral" [mojito.param <pop.int_literal  | Constant(PopIntLiteral("7"))>, mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("7"))>)]> | Constant(IntLiteral("7"))>]>>>>]>>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block81v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "AddressSpace.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block82v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block83v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block84v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block85v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block86v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block87v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block88v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "AddressSpace.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "AddressSpace.__ne__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block89v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "AddressSpace.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block90v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "AddressSpace.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "AddressSpace.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$enum$like$EnumLike"]: <() -> ()>
        {
          ^block91v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", value: builtin.string "AddressSpace._get_sum_discriminant"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bool, mojito_symbol: builtin.string "Bool", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$enum$like$EnumLike", "Floatable", "Hashable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.bool", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block92v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Known(1), Known(bool)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 0, "MAX"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 1, "MIN"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 2, "__unsafe_is_trivially_copyable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 3, "__unsafe_is_trivially_deinitable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 4, "__unsafe_is_trivially_movable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 5, "_enum_is_exhaustive"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 6, "_sum_case_names"> : mojito.meta_tuple <(kgen.string , kgen.string )>>, value: mojito.param <mojito.meta_tuple <(kgen.string , kgen.string )> | Constant(Tuple[KgenString("False"), KgenString("True")])>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 7, "max"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 8, "min"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block93v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Bool.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block94v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block95v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block96v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block97v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block98v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block99v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block100v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Bool.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block101v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Bool.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Bool.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Bool.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Bool.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Bool.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Bool.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block102v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Bool.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Floatable"]: <() -> ()>
        {
          ^block103v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "Bool.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block104v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Bool.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block105v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "Bool.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block106v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$enum$like$EnumLike"]: <() -> ()>
        {
          ^block107v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", value: builtin.string "Bool._get_sum_discriminant"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier DType, mojito_symbol: builtin.string "DType", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Equatable", "Hashable", "ImplicitlyCopyable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.dtype", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block108v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.dtype ]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 0, "_mlir_type"> : kgen.type >, value: builtin.type kgen.dtype ]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 1, "_uint1"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(_uint1))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(_uint1))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 2, "_uint2"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(_uint2))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(_uint2))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 3, "_uint4"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(_uint4))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(_uint4))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 4, "bfloat16"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(bfloat16))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(bfloat16))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 5, "bool"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(bool))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(bool))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 6, "float16"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float16))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float16))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 7, "float32"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float32))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float32))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 8, "float4_e2m1fn"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float4_e2m1fn))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float4_e2m1fn))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 9, "float64"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float64))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float64))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 10, "float6_e2m3fn"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float6_e2m3fn))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float6_e2m3fn))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 11, "float6_e3m2fn"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float6_e3m2fn))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float6_e3m2fn))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 12, "float8_e3m4"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e3m4))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float8_e3m4))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 13, "float8_e4m3fn"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e4m3fn))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float8_e4m3fn))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 14, "float8_e4m3fnuz"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e4m3fnuz))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float8_e4m3fnuz))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 15, "float8_e5m2"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e5m2))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float8_e5m2))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 16, "float8_e5m2fnuz"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e5m2fnuz))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float8_e5m2fnuz))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 17, "float8_e8m0fnu"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(float8_e8m0fnu))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(float8_e8m0fnu))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 18, "int"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(int))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 19, "int128"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int128))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(int128))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 20, "int16"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int16))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(int16))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 21, "int256"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int256))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(int256))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 22, "int32"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int32))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(int32))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 23, "int64"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int64))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(int64))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 24, "int8"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int8))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(int8))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 25, "uint"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(uint))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 26, "uint128"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint128))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(uint128))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 27, "uint16"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint16))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(uint16))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 28, "uint256"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint256))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(uint256))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 29, "uint32"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint32))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(uint32))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 30, "uint64"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint64))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(uint64))>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"DType", 31, "uint8"> : lit.struct <"DType" []>>, value: mojito.param <lit.struct <"DType" []> | StructValue<["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(uint8))>], mojito.param <lit.struct <"DType" []> | Apply<"DType.__init__" [mojito.param <kgen.dtype  | Constant(Dtype(uint8))>]>>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block109v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "DType.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block110v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block111v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block112v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block113v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block114v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block115v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block116v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "DType.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "DType.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block117v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "DType.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block118v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "DType.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "DType.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier IntLiteral, mojito_symbol: builtin.string "IntLiteral", params: builtin.type kgen.generator <[pop.int_literal ], kgen.none , <[<"value", PosOrKw, NotVararg, Absent>] {}>, [Value<"IntLiteral", 0>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "__module$std$math$math$Ceilable", "Defaultable", "__module$std$math$math$Floorable", "Indexer", "Intable", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.int_literal", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block119v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block120v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "IntLiteral.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block121v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block122v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block123v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block124v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block125v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block126v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block127v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "IntLiteral.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block128v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "IntLiteral.__init__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block129v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "IntLiteral.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block130v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "IntLiteral.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block131v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "IntLiteral.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block132v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "IntLiteral.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block133v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "IntLiteral.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block134v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "IntLiteral.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Optional, mojito_symbol: builtin.string "Optional", params: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Optional", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Copyable", "Defaultable", "Deinitable", "__module$std$builtin$enum$like$UnionLike", "Equatable", "Hashable", "ImplicitlyCopyable", "__module$std$iter$Iterable", "__module$std$iter$IterableOwned", "Movable", "RegisterPassable", "Writable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "type 'Optional' does not conform to 'Deinitable' and must be explicitly destroyed", mojito_struct_decl: mojito.struct_decl <"std.collections.optional", [[Bool(true)], [Conforms<Param(<"Optional", 0, "T">), "Copyable">], [Bool(true)], [Conforms<Param(<"Optional", 0, "T">), "Deinitable">], [Bool(true)], [Conforms<Param(<"Optional", 0, "T">), "Equatable">], [Conforms<Param(<"Optional", 0, "T">), "Hashable">], [Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">], [Conforms<Param(<"Optional", 0, "T">), "Copyable">], [And<Conforms<Param(<"Optional", 0, "T">), "Movable">, Conforms<Param(<"Optional", 0, "T">), "Deinitable">>], [Conforms<Param(<"Optional", 0, "T">), "Movable">], [Conforms<Param(<"Optional", 0, "T">), "RegisterPassable">], [Conforms<Param(<"Optional", 0, "T">), "Writable">]], [<"__copyinit__", "Optional.__copyinit__">, <"__deinit__", "Optional.__deinit__">, <"__moveinit__", "Optional.__moveinit__">], [<"and_then", false>, <"deinit_assert_empty", false>, <"deinit_with", false>, <"map", false>, <"or_else", false>], false, [], [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"IteratorType", [Value(<"Optional.IteratorType", 0, "iterable_mut">), Origin(2), Origin(3)], lit.struct <"__module$std$collections$optional$_OptionalIter" [Val(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>), Origin<Binder(3), Origin>, Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>), Origin<Binder(3), Origin>]>>, <"_union_elt_type_for_case", [Value(<"Optional._union_elt_type_for_case", 0, "id">)], kgen.param <Expr(mojito.param <lit.trait <"AnyType"> | Select<[lit.struct <"Tuple" []>, kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>], kgen.param_decl_ref <"Optional._union_elt_type_for_case", 0, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>>)>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_iterable_origin", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Optional.IteratorType", 0>, Origin<"Optional.IteratorType", 1, 2, true, Absent>, Origin<"Optional.IteratorType", 2, 3, false, Some(2)>]>, mojito.param <kgen.type  | TypeShape(lit.struct <"__module$std$collections$optional$_OptionalIter" [Val(kgen.param_decl_ref <"Optional.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>), Origin<Binder(3), Origin>, Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>), Origin<Binder(3), Origin>]>)>>, <"_union_elt_type_for_case", kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.none , <[<"id", PosOrKw, NotVararg, Absent>] {}>, [Value<"Optional._union_elt_type_for_case", 0>]>, mojito.param <kgen.type  | TypeShape(kgen.param <Expr(mojito.param <lit.trait <"AnyType"> | Select<[lit.struct <"Tuple" []>, kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>], kgen.param_decl_ref <"Optional._union_elt_type_for_case", 0, "id"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>>)>)>>]>]: <() -> ()>
    {
      ^block135v1():
        lit.struct_field () [] [name: builtin.string "data", type: builtin.type lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>), Origin<Untracked(lit.origin <Known(true)>), Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_none", type: builtin.type lit.struct <"Tuple" []>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 1, "IteratorOwnedType"> : kgen.type >, value: builtin.type lit.struct <"__module$std$collections$optional$_OptionalOwnedIter" [Ty(kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 2, "_enum_is_exhaustive"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 3, "_sum_case_names"> : mojito.meta_tuple <(kgen.string , kgen.string )>>, value: mojito.param <mojito.meta_tuple <(kgen.string , kgen.string )> | Constant(Tuple[KgenString("none"), KgenString("some")])>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Optional", 4, "_union_case_types"> : kgen.param_list <lit.trait <"AnyType">>>, value: mojito.param <kgen.param_list <lit.trait <"AnyType">> | ListTabulate<mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(2))>, mojito.param <lit.trait <"AnyType"> | Select<[lit.struct <"Tuple" []>, kgen.param <Binder<<"Optional", 0, "T"> ["AnyType"]; ; >>], kgen.param_index_ref <0, 0> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "Copyable">, Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block136v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Optional.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block137v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "Copyable">, Conforms<Param(<"Optional", 0, "T">), "ImplicitlyCopyable">, Conforms<Param(<"Optional", 0, "T">), "Movable">, Conforms<Param(<"Optional", 0, "T">), "RegisterPassable">]>]: <() -> ()>
        {
          ^block138v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Param(<"Optional", 0, "T">), "Deinitable">]>]: <() -> ()>
        {
          ^block139v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block140v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block141v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block142v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block143v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Optional.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block144v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Optional.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block145v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Optional.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Optional.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block146v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Optional.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block147v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Optional.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Optional.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$enum$like$UnionLike"]: <() -> ()>
        {
          ^block148v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._get_sum_discriminant$ov$", value: builtin.string "Optional._get_sum_discriminant"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._unsafe_get_union_payload$ov$$ct$id", value: builtin.string "Optional._unsafe_get_union_payload"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterable"]: <() -> ()>
        {
          ^block149v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "Optional.__iter__$ov$SelfRef"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$IterableOwned"]: <() -> ()>
        {
          ^block150v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfVar", value: builtin.string "Optional.__iter__$ov$SelfVar"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Origin, mojito_symbol: builtin.string "Origin", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"_mlir_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Origin", 0>, Origin<"Origin", 1, 1, true, Absent>]>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.origin", [[Bool(true)]], [], [], false, [], [], [], [<"_get_element", kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.none , <[<"index", PosOrKw, NotVararg, Absent>] {}>, [Value<"Origin._get_element", 0>]>, mojito.param <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<Element<Binder(1), Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, Origin>]> | StructValue<[], mojito.param <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<Element<Binder(1), Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, Origin>]> | Apply<"Origin.__init__$ov$" [mojito.param <kgen.type  | TypeShape(lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<Element<Binder(1), Expr(kgen.param_decl_ref <"Origin._get_element", 0, "index"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, Origin>]>)>]>>>>>, <"_get_owned_interior", kgen.generator <[kgen.string , lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>], kgen.none , <[<"$value_name", Inferred, NotVararg, Absent>, <"name", PosOrKw, NotVararg, Absent>] {}>, [Value<"Origin._get_owned_interior", 0>, Value<"Origin._get_owned_interior", 1>]>, mojito.param <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<Interior<Binder(1), Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)>, Origin>]> | StructValue<[], mojito.param <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<Interior<Binder(1), Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)>, Origin>]> | Apply<"Origin.__init__$ov$" [mojito.param <kgen.type  | TypeShape(lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<Interior<Binder(1), Expr(kgen.param_decl_ref <"Origin._get_owned_interior", 1, "name"> : lit.struct <"StringLiteral" [Val(kgen.param_decl_ref <"Origin._get_owned_interior", 0, "$value_name"> : kgen.string )]>)>, Origin>]>)>]>>>>>]>]: <() -> ()>
    {
      ^block151v1():
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Origin", 0, "_subtree"> : lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<Subtree(Binder(1)), Origin>]>>, value: mojito.param <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<Subtree(Binder(1)), Origin>]> | StructValue<[], mojito.param <lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<Subtree(Binder(1)), Origin>]> | Apply<"Origin.__init__$ov$" [mojito.param <kgen.type  | TypeShape(lit.struct <"Origin" [Val(kgen.param_decl_ref <"Origin", 0, "mut"> : lit.struct <"Bool" []>), Origin<Subtree(Binder(1)), Origin>]>)>]>>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block152v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Origin.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block153v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block154v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block155v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block156v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block157v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block158v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier ParameterList, mojito_symbol: builtin.string "ParameterList", params: builtin.type kgen.generator <[lit.trait <"AnyType">, kgen.param_list <kgen.param <Binder<<"ParameterList", 0, "T"> ["AnyType"]; ; >>>], kgen.none , <[<"T", Inferred, NotVararg, Absent>, <"values", PosOrKw, NotVararg, Absent>] {}>, [Type<"ParameterList", 0, Absent, Absent>, Value<"ParameterList", 1>]>, canonicalTrait: builtin.type lit.trait <"Sized", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.variadics", [[Bool(true)], [Bool(true)], [Conforms<Param(<"ParameterList", 0, "T">), "Writable">]], [], [], false, [], [<"write_to", 1>, <"write_repr_to", 1>], [<"empty_of", [Type(<"ParameterList.empty_of", 0, "T">)], lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.empty_of", 0, "T"> ["AnyType"]; ; >>), Val(mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>)]>>, <"of", [Type(<"ParameterList.of", 0, "T">), Type(<"ParameterList.of", 1, "*values">)], lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"ParameterList.of", 1, "values.values"> : kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>)]>>], [<"empty_of", kgen.generator <[lit.trait <"AnyType">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"ParameterList.empty_of", 0, Absent, Absent>]>, mojito.param <kgen.type  | TypeShape(lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.empty_of", 0, "T"> ["AnyType"]; ; >>), Val(mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>)]>)>>, <"of", kgen.generator <[lit.trait <"AnyType">, kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>, lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"ParameterList.of", 1, "values.values"> : kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>)]>], kgen.none , <[<"T", Inferred, NotVararg, Absent>, <"values.values", Inferred, NotVararg, Absent>, <"*values", PosOrKw, PosVararg, Absent>] {}>, [Type<"ParameterList.of", 0, Absent, Absent>, Value<"ParameterList.of", 1>, Value<"ParameterList.of", 2>]>, mojito.param <kgen.type  | TypeShape(lit.struct <"ParameterList" [Ty(kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>), Val(kgen.param_decl_ref <"ParameterList.of", 1, "values.values"> : kgen.param_list <kgen.param <Binder<<"ParameterList.of", 0, "T"> ["AnyType"]; ; >>>)]>)>>]>]: <() -> ()>
    {
      ^block159v1():
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"ParameterList", 0, "_mlir_type"> : kgen.type >, value: builtin.type kgen.param_list <kgen.param <Binder<<"ParameterList", 0, "T"> ["AnyType"]; ; >>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"ParameterList", 1, "length"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>, value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | PackQuery<kgen.param_decl_ref <"ParameterList", 1, "values"> : kgen.param_list <kgen.param <Binder<<"ParameterList", 0, "T"> ["AnyType"]; ; >>>, Length>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block160v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "ParameterList.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block161v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block162v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block163v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block164v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block165v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block166v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block167v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "ParameterList.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block168v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "ParameterList.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "ParameterList.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Pointer, mojito_symbol: builtin.string "Pointer", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, lit.struct <"AddressSpace" []>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>, <"address_space", Kw, NotVararg, Value(mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>]>>>>)>] {}>, [Value<"Pointer", 0>, Type<"Pointer", 1, Absent, Absent>, Origin<"Pointer", 2, 2, false, Absent>, Value<"Pointer", 3>]>, canonicalTrait: builtin.type lit.trait <"Comparable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.memory.pointer", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"_OriginCastType", [Value(<"Pointer._OriginCastType", 0, "target_mut">), Origin(5), Origin(6)], lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer._OriginCastType", 0, "target_mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<Binder(6), Origin>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>>], [<"_OriginCastType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Pointer._OriginCastType", 0, "target_mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Pointer._OriginCastType", 0, "target_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"target_mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_target_origin", Inferred, NotVararg, Absent>, <"target_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Pointer._OriginCastType", 0>, Origin<"Pointer._OriginCastType", 1, 5, true, Absent>, Origin<"Pointer._OriginCastType", 2, 6, false, Some(5)>]>, mojito.param <kgen.type  | TypeShape(lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer._OriginCastType", 0, "target_mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<Binder(6), Origin>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>)>>]>]: <() -> ()>
    {
      ^block169v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.pointer <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Pointer", 0, "_mlir_lit_ref"> : kgen.type >, value: builtin.type lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, Binder(2) : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Pointer", 1, "_mlir_type"> : kgen.type >, value: builtin.type kgen.pointer <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block170v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Pointer.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block171v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block172v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block173v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block174v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block175v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block176v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block177v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Pointer.__eq__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Pointer.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Pointer.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Pointer.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Pointer.__lt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Pointer.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block178v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "Pointer.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block179v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Pointer.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Pointer.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <"Absable", "Boolable", "__module$std$math$math$Ceilable", "__module$std$math$math$CeilDivable", "Comparable", "Defaultable", "__module$std$math$math$DivModable", "Equatable", "__module$std$math$math$Floorable", "Hashable", "Indexer", "Intable", "Roundable", "Sized", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable", "__module$std$builtin$int$_FromInt">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [<"_T", [Value(<"Self._T", 0, "length">)], lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>>], [<"_T", kgen.generator <[lit.struct <"SIMDLength" []>], kgen.none , <[<"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"Self._T", 0>]>, mojito.param <kgen.type  | TypeShape(lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"Self._T", 0, "length"> : lit.struct <"SIMDLength" []>)]>)>>]>]: <() -> ()>
    {
      ^block180v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 0, "_Mask"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(bool)]>)>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 1, "_mlir_type"> : kgen.type >, value: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 2, "MAX"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Op<simd_splat [mojito.param <kgen.type  | TypeShape(kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>)>, mojito.param <kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Field<mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_or_inf" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>, "_mlir_value">>]>>], mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [mojito.param <kgen.type  | TypeShape(lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_or_inf" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 3, "MAX_FINITE"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Op<simd_splat [mojito.param <kgen.type  | TypeShape(kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>)>, mojito.param <kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Field<mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_finite" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>, "_mlir_value">>]>>], mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [mojito.param <kgen.type  | TypeShape(lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_finite" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 4, "MIN"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Op<simd_splat [mojito.param <kgen.type  | TypeShape(kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>)>, mojito.param <kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Field<mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_or_neg_inf" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>, "_mlir_value">>]>>], mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [mojito.param <kgen.type  | TypeShape(lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_or_neg_inf" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 5, "MIN_FINITE"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Op<simd_splat [mojito.param <kgen.type  | TypeShape(kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>)>, mojito.param <kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Field<mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_finite" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>, "_mlir_value">>]>>], mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [mojito.param <kgen.type  | TypeShape(lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_finite" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 6, "max"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Op<simd_splat [mojito.param <kgen.type  | TypeShape(kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>)>, mojito.param <kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Field<mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_or_inf" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>, "_mlir_value">>]>>], mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [mojito.param <kgen.type  | TypeShape(lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_or_inf" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 7, "max_finite"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Op<simd_splat [mojito.param <kgen.type  | TypeShape(kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>)>, mojito.param <kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Field<mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_finite" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>, "_mlir_value">>]>>], mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [mojito.param <kgen.type  | TypeShape(lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$max_finite" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 8, "min"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Op<simd_splat [mojito.param <kgen.type  | TypeShape(kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>)>, mojito.param <kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Field<mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_or_neg_inf" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>, "_mlir_value">>]>>], mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [mojito.param <kgen.type  | TypeShape(lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_or_neg_inf" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>]>>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"SIMD", 9, "min_finite"> : lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>>, value: mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Op<simd_splat [mojito.param <kgen.type  | TypeShape(kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>)>, mojito.param <kgen.simd <Known(1), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)> | Field<mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_finite" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>, "_mlir_value">>]>>], mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]> | Apply<"SIMD.__init__$ov$Scalar$dtype$" [mojito.param <kgen.type  | TypeShape(lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>)]>)>, mojito.param <lit.struct <"SIMD" [Val(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$utils$numerics$min_finite" [kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>]>>]>>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block181v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMD.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block182v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block183v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block184v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block185v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block186v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block187v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Absable"]: <() -> ()>
        {
          ^block188v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__abs__$ov$", value: builtin.string "SIMD.__abs__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block189v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "SIMD.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block190v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMD.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMD.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMD.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMD.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block191v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "SIMD.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block192v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMD.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMD.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block193v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "SIMD.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block194v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMD.__mlir_index__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Intable"]: <() -> ()>
        {
          ^block195v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "SIMD.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Roundable"]: <() -> ()>
        {
          ^block196v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$", value: builtin.string "SIMD.__round__$ov$"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__round__$ov$Int", value: builtin.string "SIMD.__round__$ov$Int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block197v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "SIMD.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block198v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "SIMD.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$_FromInt"]: <() -> ()>
        {
          ^block199v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$Int$kw$from_int", value: builtin.string "SIMD.__init__$ov$Int$kw$from_int"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$CeilDivable"]: <() -> ()>
        {
          ^block200v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceildiv__$ov$Self", value: builtin.string "SIMD.__ceildiv__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Ceilable"]: <() -> ()>
        {
          ^block201v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ceil__$ov$", value: builtin.string "SIMD.__ceil__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$DivModable"]: <() -> ()>
        {
          ^block202v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__divmod__$ov$Self", value: builtin.string "SIMD.__divmod__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Floorable"]: <() -> ()>
        {
          ^block203v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__floor__$ov$", value: builtin.string "SIMD.__floor__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$math$math$Truncable"]: <() -> ()>
        {
          ^block204v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__trunc__$ov$", value: builtin.string "SIMD.__trunc__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMDLength, mojito_symbol: builtin.string "SIMDLength", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Comparable", "Equatable", "ImplicitlyCopyable", "Indexer", "TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.simd_length", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>], [], []>]: <() -> ()>
    {
      ^block205v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type mojito.index ]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block206v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "SIMDLength.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block207v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block208v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block209v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block210v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block211v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block212v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block213v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "SIMDLength.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "SIMDLength.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "SIMDLength.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "SIMDLength.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block214v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "SIMDLength.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "SIMDLength.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Indexer"]: <() -> ()>
        {
          ^block215v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__mlir_index__$ov$", value: builtin.string "SIMDLength.__mlir_index__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Span, mojito_symbol: builtin.string "Span", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Span", 0>, Origin<"Span", 1, 1, true, Absent>, Type<"Span", 2, Absent, Absent>, Origin<"Span", 3, 3, false, Some(1)>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Equatable", "ImplicitlyCopyable", "__module$std$iter$Iterable", "Movable", "Sized", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.span", [[Bool(true)], [Conforms<Param(<"Span", 2, "T">), "Equatable">], [Bool(true)], [Conforms<Param(<"Span", 2, "T">), "Copyable">], [Bool(true)], [Bool(true)], [Bool(true)], [Conforms<Param(<"Span", 2, "T">), "Writable">]], [], [], false, [], [<"__ne__", 1>, <"write_to", 1>], [<"IteratorType", [Value(<"Span.IteratorType", 0, "iterable_mut">), Origin(5), Origin(6)], lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<Binder(3), Origin>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<Binder(3), Origin>]>>, <"_OriginCastType", [Value(<"Span._OriginCastType", 0, "$_mlir_origin_target_origin">), Value(<"Span._OriginCastType", 1, "target_origin">)], lit.struct <"Span" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<Binder(5), Origin>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<Binder(5), Origin>]>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Span.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_iterable_origin", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"Span.IteratorType", 0>, Origin<"Span.IteratorType", 1, 5, true, Absent>, Origin<"Span.IteratorType", 2, 6, false, Some(5)>]>, mojito.param <kgen.type  | TypeShape(lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<Binder(3), Origin>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<Binder(3), Origin>]>)>>, <"_OriginCastType", kgen.generator <[lit.origin <Expr(kgen.param_decl_ref <"$unbound:mut", 0, "mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"$_mlir_origin_target_origin", Inferred, NotVararg, Absent>, <"target_origin", PosOrKw, NotVararg, Absent>] {}>, [Origin<"Span._OriginCastType", 0, 4, true, Absent>, Origin<"Span._OriginCastType", 1, 5, false, Some(4)>]>, mojito.param <kgen.type  | TypeShape(lit.struct <"Span" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Origin<Binder(5), Origin>, Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<Binder(5), Origin>]>)>>]>]: <() -> ()>
    {
      ^block216v1():
        lit.struct_field () [] [name: builtin.string "_data", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Span", 0, "mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>), Origin<Binder(3), Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Span", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"Span", 2, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block217v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Span.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block218v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true), Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block219v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block220v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block221v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block222v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block223v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block224v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "Span.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block225v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Span.__eq__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Span.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block226v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "Span.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block227v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Span.write_repr_to"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Span.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterable"]: <() -> ()>
        {
          ^block228v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "Span.__iter__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier StringLiteral, mojito_symbol: builtin.string "StringLiteral", params: builtin.type kgen.generator <[kgen.string ], kgen.none , <[<"value", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringLiteral", 0>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Defaultable", "__module$std$builtin$floatable$FloatableRaising", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.string_literal", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"write_to", 1>, <"write_repr_to", 1>], [<"_from", [Value(<"StringLiteral._from", 0, "s">)], lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Apply<"__module$std$collections$string$string$span$_get_kgen_string" [mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>, kgen.param_decl_ref <"StringLiteral._from", 0, "s"> : lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Field<StaticRoot, "__constants__">, Origin>, Origin<Field<StaticRoot, "__constants__">, Origin>]>, mojito.param <lit.struct <"ParameterList" []> | Constant(Struct<"ParameterList" []>)>]>>)]>>], [<"_from", kgen.generator <[lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Field<StaticRoot, "__constants__">, Origin>, Origin<Field<StaticRoot, "__constants__">, Origin>]>], kgen.none , <[<"s", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringLiteral._from", 0>]>, mojito.param <kgen.type  | TypeShape(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Apply<"__module$std$collections$string$string$span$_get_kgen_string" [mojito.param <mojito.meta_tuple <()> | Constant(Tuple[])>, kgen.param_decl_ref <"StringLiteral._from", 0, "s"> : lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Field<StaticRoot, "__constants__">, Origin>, Origin<Field<StaticRoot, "__constants__">, Origin>]>, mojito.param <lit.struct <"ParameterList" []> | Constant(Struct<"ParameterList" []>)>]>>)]>)>>]>]: <() -> ()>
    {
      ^block229v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block230v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "StringLiteral.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block231v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block232v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block233v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block234v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block235v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block236v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block237v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "StringLiteral.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block238v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "StringLiteral.__init__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block239v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringLiteral.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringLiteral.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block240v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "StringLiteral.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block241v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "StringLiteral.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block242v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "StringLiteral.__fspath__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier StringSpan, mojito_symbol: builtin.string "StringSpan", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"StringSpan", 0>, Origin<"StringSpan", 1, 1, true, Absent>, Origin<"StringSpan", 2, 2, false, Some(1)>]>, canonicalTrait: builtin.type lit.trait <"Boolable", "Defaultable", "Equatable", "__module$std$builtin$floatable$FloatableRaising", "Hashable", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "Writable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.string", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block243v1():
        lit.struct_field () [] [name: builtin.string "_data", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"StringSpan", 0, "mut"> : lit.struct <"Bool" []>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(uint8)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Binder(2), Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"StringSpan", 0, "Immutable"> : kgen.type >, value: builtin.type lit.struct <"StringSpan" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<MutCast<Binder(2) : lit.origin <Known(false)>>, Origin>, Origin<MutCast<Binder(2) : lit.origin <Known(false)>>, Origin>]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block244v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "StringSpan.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block245v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block246v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block247v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block248v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block249v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block250v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Boolable"]: <() -> ()>
        {
          ^block251v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__bool__$ov$", value: builtin.string "StringSpan.__bool__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block252v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "StringSpan.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block253v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "StringSpan.__eq__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "StringSpan.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block254v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "StringSpan.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block255v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringSpan.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "StringSpan.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$floatable$FloatableRaising"]: <() -> ()>
        {
          ^block256v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__float__$ov$", value: builtin.string "StringSpan.__float__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$int$IntableRaising"]: <() -> ()>
        {
          ^block257v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__int__$ov$", value: builtin.string "StringSpan.__int__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$string$PathLike"]: <() -> ()>
        {
          ^block258v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__fspath__$ov$", value: builtin.string "StringSpan.__fspath__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Tuple, mojito_symbol: builtin.string "Tuple", params: builtin.type kgen.generator <[lit.trait <"Movable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>), Val(kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>)]>], kgen.none , <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Type<"Tuple", 0, Absent, Absent>, Value<"Tuple", 1>]>, canonicalTrait: builtin.type lit.trait <"Comparable", "Copyable", "Defaultable", "Equatable", "Hashable", "ImplicitlyCopyable", "Deinitable", "Movable", "RegisterPassable", "Sized", "Writable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "Use `deinit_with()` to explicitly destroy a `Tuple` with non-`Deinitable` elements", mojito_struct_decl: mojito.struct_decl <"std.builtin.tuple", [[And<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Comparable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Equatable">>], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Defaultable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Equatable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Hashable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">], [Bool(true)], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">], [Bool(true)], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Writable">]], [<"__copyinit__", "Tuple.__copyinit__">, <"__deinit__", "Tuple.__deinit__">, <"__moveinit__", "Tuple.__moveinit__">], [<"concat", false>, <"consume_elements", false>, <"deinit_with", false>, <"reverse", false>], true, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block259v1():
        lit.struct_field () [] [name: builtin.string "storage", type: builtin.type kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 0, "__unsafe_is_trivially_copyable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | PackQuery<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Predicate<Trivial(Copyable), true>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 1, "__unsafe_is_trivially_deinitable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | PackQuery<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Predicate<Trivial(Deinitable), true>>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 2, "__unsafe_is_trivially_movable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | PackQuery<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Predicate<Trivial(Movable), true>>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block260v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Tuple.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">]>]: <() -> ()>
        {
          ^block261v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">, Bool(true), Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">]>]: <() -> ()>
        {
          ^block262v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">]>]: <() -> ()>
        {
          ^block263v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[And<Or<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">>, Eq<Expr(mojito.param <lit.struct <"Bool" []> | PackQuery<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Predicate<Trivial(Copyable), true>>>), Value(Bool(true))>>]>]: <() -> ()>
        {
          ^block264v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Or<Or<Or<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">>, Bool(true)>, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">>, Eq<Expr(mojito.param <lit.struct <"Bool" []> | PackQuery<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Predicate<Trivial(Movable), true>>>), Value(Bool(true))>>]>]: <() -> ()>
        {
          ^block265v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">, Eq<Expr(mojito.param <lit.struct <"Bool" []> | PackQuery<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Predicate<Trivial(Deinitable), true>>>), Value(Bool(true))>>]>]: <() -> ()>
        {
          ^block266v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Comparable"]: <() -> ()>
        {
          ^block267v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Tuple.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Tuple.__ge__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Tuple.__gt__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Tuple.__le__$ov$Self"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Tuple.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Tuple.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Defaultable"]: <() -> ()>
        {
          ^block268v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", value: builtin.string "Tuple.__init__$ov$"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Equatable"]: <() -> ()>
        {
          ^block269v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__eq__$ov$Self", value: builtin.string "Tuple.__eq__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Tuple.__ne__$ov$Self"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Hashable"]: <() -> ()>
        {
          ^block270v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__hash__$ov$Some$u5B$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher$u5D$$$u5F$$u5F$module$u24$std$u24$hash$u24$hasher$u24$Hasher", value: builtin.string "Tuple.__hash__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block271v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "Tuple.__len__$ov$SelfRead"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block272v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Tuple.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Tuple.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier TypeList, mojito_symbol: builtin.string "TypeList", params: builtin.type kgen.generator <[lit.meta <lit.trait <"AnyType">>, kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>], kgen.none , <[<"Trait", Inferred, NotVararg, Absent>, <"values", PosOrKw, NotVararg, Absent>] {}>, [Value<"TypeList", 0>, Value<"TypeList", 1>]>, canonicalTrait: builtin.type lit.trait <"Sized", "TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.variadics", [[Bool(true)], [Bool(true)]], [], [], false, [], [], [<"__getitem_param__", [Value(<"TypeList.__getitem_param__", 0, "idx">)], kgen.param <Expr(mojito.param <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)> | ListGet<kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Known(1), Known(int)> | Op<cast_from_builtin [mojito.param <mojito.index  | Field<kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value">>]>>], mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"$scalar_from_storage" [mojito.param <kgen.simd <Known(1), Known(int)> | Op<cast_from_builtin [mojito.param <mojito.index  | Field<kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value">>]>>]>>>>>>)>>, <"_get_type_at_index", [Value(<"TypeList._get_type_at_index", 0, "idx">)], kgen.param <Expr(mojito.param <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)> | ListGet<kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Known(1), Known(int)> | Op<cast_from_builtin [kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index ]>>], mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"$scalar_from_storage" [mojito.param <kgen.simd <Known(1), Known(int)> | Op<cast_from_builtin [kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index ]>>]>>>>>>)>>, <"of", [Value(<"TypeList.of", 0, "Trait">), Type(<"TypeList.of", 1, "*Ts">)], lit.struct <"TypeList" [Val(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>), Val(kgen.param_decl_ref <"TypeList.of", 1, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>)]>>], [<"__getitem_param__", kgen.generator <[lit.struct <"SIMDLength" []>], kgen.none , <[<"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"TypeList.__getitem_param__", 0>]>, mojito.param <kgen.type  | TypeShape(kgen.param <Expr(mojito.param <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)> | ListGet<kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Known(1), Known(int)> | Op<cast_from_builtin [mojito.param <mojito.index  | Field<kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value">>]>>], mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"$scalar_from_storage" [mojito.param <kgen.simd <Known(1), Known(int)> | Op<cast_from_builtin [mojito.param <mojito.index  | Field<kgen.param_decl_ref <"TypeList.__getitem_param__", 0, "idx"> : lit.struct <"SIMDLength" []>, "_mlir_value">>]>>]>>>>>>)>)>>, <"_get_type_at_index", kgen.generator <[mojito.index ], kgen.none , <[<"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"TypeList._get_type_at_index", 0>]>, mojito.param <kgen.type  | TypeShape(kgen.param <Expr(mojito.param <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)> | ListGet<kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | StructValue<["_mlir_value": mojito.param <kgen.simd <Known(1), Known(int)> | Op<cast_from_builtin [kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index ]>>], mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"$scalar_from_storage" [mojito.param <kgen.simd <Known(1), Known(int)> | Op<cast_from_builtin [kgen.param_decl_ref <"TypeList._get_type_at_index", 0, "idx"> : mojito.index ]>>]>>>>>>)>)>>, <"of", kgen.generator <[lit.meta <lit.trait <"AnyType">>, lit.trait <"AnyType">, lit.struct <"TypeList" [Val(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>), Val(kgen.param_decl_ref <"TypeList.of", 1, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>)]>], kgen.none , <[<"Trait", Inferred, NotVararg, Absent>, <"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Value<"TypeList.of", 0>, Type<"TypeList.of", 1, Some(<"TypeList.of", 0, "Trait">), Absent>, Value<"TypeList.of", 2>]>, mojito.param <kgen.type  | TypeShape(lit.struct <"TypeList" [Val(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>), Val(kgen.param_decl_ref <"TypeList.of", 1, "Ts"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList.of", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>)]>)>>]>]: <() -> ()>
    {
      ^block273v1():
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"TypeList", 0, "_mlir_type"> : kgen.type >, value: builtin.type kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"TypeList", 1, "_raw_length"> : mojito.index >, value: mojito.param <mojito.index  | Op<cast_to_builtin [mojito.param <kgen.simd <Known(1), Known(int)> | Field<mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | PackQuery<kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, Length>>, "_mlir_value">>]>>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"TypeList", 2, "length"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>, value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | PackQuery<kgen.param_decl_ref <"TypeList", 1, "values"> : kgen.param_list <kgen.param <Expr(kgen.param_decl_ref <"TypeList", 0, "Trait"> : lit.meta <lit.trait <"AnyType">>)>>, Length>>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block274v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "TypeList.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block275v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block276v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block277v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block278v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block279v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block280v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block281v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "TypeList.__len__"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_collections_optional__OptionalIter, mojito_symbol: builtin.string "__module$std$collections$optional$_OptionalIter", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 0, "mut"> : lit.struct <"Bool" []>)>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$collections$optional$_OptionalIter", 0>, Origin<"__module$std$collections$optional$_OptionalIter", 1, 1, true, Absent>, Type<"__module$std$collections$optional$_OptionalIter", 2, Absent, Absent>, Origin<"__module$std$collections$optional$_OptionalIter", 3, 3, false, Some(1)>]>, canonicalTrait: builtin.type lit.trait <"__module$std$iter$Iterator">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.collections.optional", [[Conforms<Param(<"__module$std$collections$optional$_OptionalIter", 2, "T">), "Copyable">]], [], [], false, [], [<"bounds", 0>], [], []>]: <() -> ()>
    {
      ^block282v1():
        lit.struct_field () [] [name: builtin.string "src", type: builtin.type lit.struct <"Pointer" [Val(kgen.param_decl_ref <"__module$std$collections$optional$_OptionalIter", 0, "mut"> : lit.struct <"Bool" []>), Ty(lit.struct <"Optional" [Ty(kgen.param <Binder<<"__module$std$collections$optional$_OptionalIter", 2, "T"> ["AnyType"]; ; >>)]>), Origin<Binder(3), Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "index", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$collections$optional$_OptionalIter", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"__module$std$collections$optional$_OptionalIter", 2, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block283v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block284v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block285v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block286v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block287v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block288v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block289v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "__module$std$collections$optional$_OptionalIter.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "__module$std$collections$optional$_OptionalIter.bounds$ov$"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_collections_optional__OptionalOwnedIter, mojito_symbol: builtin.string "__module$std$collections$optional$_OptionalOwnedIter", params: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$collections$optional$_OptionalOwnedIter", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Deinitable", "__module$std$iter$Iterator", "Movable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "type '_OptionalOwnedIter' does not conform to 'Deinitable' and must be explicitly destroyed", mojito_struct_decl: mojito.struct_decl <"std.collections.optional", [[Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Deinitable">], [Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">], [Bool(true)]], [<"__deinit__", "__module$std$collections$optional$_OptionalOwnedIter.__deinit__">, <"__moveinit__", "__module$std$collections$optional$_OptionalOwnedIter.__moveinit__">], [], false, [], [<"bounds", 0>], [], []>]: <() -> ()>
    {
      ^block290v1():
        lit.struct_field () [] [name: builtin.string "data", type: builtin.type lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Binder<<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T"> ["AnyType"]; ; >>), Origin<Untracked(lit.origin <Known(true)>), Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "size", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "index", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$collections$optional$_OptionalOwnedIter", 0, "Element"> : kgen.type >, value: builtin.type kgen.param <Binder<<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T"> ["AnyType"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block291v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block292v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">, Bool(true)]>]: <() -> ()>
        {
          ^block293v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Deinitable">, Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">]>]: <() -> ()>
        {
          ^block294v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Or<Conforms<Param(<"__module$std$collections$optional$_OptionalOwnedIter", 0, "T">), "Movable">, Bool(true)>]>]: <() -> ()>
        {
          ^block295v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block296v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block297v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "__module$std$collections$optional$_OptionalOwnedIter.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "__module$std$collections$optional$_OptionalOwnedIter.bounds$ov$"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_range__ZeroStartingRange, mojito_symbol: builtin.string "__module$std$range$_ZeroStartingRange", params: builtin.type kgen.generator <[lit.struct <"DType" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Value(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)>] {}>, [Value<"__module$std$range$_ZeroStartingRange", 0>]>, canonicalTrait: builtin.type lit.trait <"Copyable", "Deinitable", "ImplicitlyCopyable", "__module$std$iter$Iterable", "__module$std$iter$Iterator", "Movable", "Sized">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.range", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [<"__copyinit__", "__module$std$range$_ZeroStartingRange.__copyinit__">, <"__deinit__", "__module$std$range$_ZeroStartingRange.__deinit__">, <"__moveinit__", "__module$std$range$_ZeroStartingRange.__moveinit__">], [], false, [], [<"bounds", 0>], [<"IteratorType", [Value(<"__module$std$range$_ZeroStartingRange.IteratorType", 0, "iterable_mut">), Origin(2), Origin(3)], lit.struct <"__module$std$range$_ZeroStartingRange" [Val(kgen.param_decl_ref <"__module$std$range$_ZeroStartingRange", 0, "dtype"> : lit.struct <"DType" []>)]>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$range$_ZeroStartingRange.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$range$_ZeroStartingRange.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_iterable_origin", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$range$_ZeroStartingRange.IteratorType", 0>, Origin<"__module$std$range$_ZeroStartingRange.IteratorType", 1, 2, true, Absent>, Origin<"__module$std$range$_ZeroStartingRange.IteratorType", 2, 3, false, Some(2)>]>, mojito.param <kgen.type  | TypeShape(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(kgen.param_decl_ref <"__module$std$range$_ZeroStartingRange", 0, "dtype"> : lit.struct <"DType" []>)]>)>>]>]: <() -> ()>
    {
      ^block298v1():
        lit.struct_field () [] [name: builtin.string "curr", type: builtin.type lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$range$_ZeroStartingRange", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "end", type: builtin.type lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$range$_ZeroStartingRange", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"__module$std$range$_ZeroStartingRange", 0, "Element"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(kgen.param_decl_ref <"__module$std$range$_ZeroStartingRange", 0, "dtype"> : lit.struct <"DType" []>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block299v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "__module$std$range$_ZeroStartingRange.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block300v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true), Bool(true), Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block301v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block302v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Or<Bool(true), Bool(true)>]>]: <() -> ()>
        {
          ^block303v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Or<Or<Or<Bool(true), Bool(true)>, Bool(true)>, Bool(true)>]>]: <() -> ()>
        {
          ^block304v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Or<Bool(true), Bool(true)>]>]: <() -> ()>
        {
          ^block305v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Sized"]: <() -> ()>
        {
          ^block306v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__len__$ov$SelfRead", value: builtin.string "__module$std$range$_ZeroStartingRange.__len__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterable"]: <() -> ()>
        {
          ^block307v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__iter__$ov$SelfRef", value: builtin.string "__module$std$range$_ZeroStartingRange.__iter__"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block308v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "__module$std$range$_ZeroStartingRange.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "__module$std$range$_ZeroStartingRange.bounds$ov$"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_span__SpanIter, mojito_symbol: builtin.string "__module$std$span$_SpanIter", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$span$_SpanIter", 0>, Origin<"__module$std$span$_SpanIter", 1, 1, true, Absent>, Type<"__module$std$span$_SpanIter", 2, Absent, Absent>, Origin<"__module$std$span$_SpanIter", 3, 3, false, Some(1)>]>, canonicalTrait: builtin.type lit.trait <"Copyable", "__module$std$iter$Iterator", "Sized">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.span", [[Bool(true)], [Conforms<Param(<"__module$std$span$_SpanIter", 2, "T">), "Copyable">], [Bool(true)]], [<"__copyinit__", "__module$std$span$_SpanIter.__copyinit__">, <"__deinit__", "__module$std$span$_SpanIter.__deinit__">, <"__moveinit__", "__module$std$span$_SpanIter.__moveinit__">], [], false, [], [<"bounds", 0>], [<"IteratorType", [Value(<"__module$std$span$_SpanIter.IteratorType", 0, "iterable_mut">), Origin(5), Origin(6)], lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<Binder(3), Origin>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<Binder(3), Origin>]>>], [<"IteratorType", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$span$_SpanIter.IteratorType", 0, "iterable_mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"iterable_mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_iterable_origin", Inferred, NotVararg, Absent>, <"iterable_origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$span$_SpanIter.IteratorType", 0>, Origin<"__module$std$span$_SpanIter.IteratorType", 1, 5, true, Absent>, Origin<"__module$std$span$_SpanIter.IteratorType", 2, 6, false, Some(5)>]>, mojito.param <kgen.type  | TypeShape(lit.struct <"__module$std$span$_SpanIter" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<Binder(3), Origin>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<Binder(3), Origin>]>)>>]>]: <() -> ()>
    {
      ^block309v1():
        lit.struct_field () [] [name: builtin.string "src", type: builtin.type lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<Binder(3), Origin>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<Binder(3), Origin>]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "index", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[And<Bool(true), Trivial<Copyable, Type(lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<Binder(3), Origin>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<Binder(3), Origin>]>)>>]>]: <() -> ()>
        {
          ^block314v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Bool(true), Trivial<Movable, Type(lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<Binder(3), Origin>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<Binder(3), Origin>]>)>>]>]: <() -> ()>
        {
          ^block315v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Bool(true), Trivial<Deinitable, Type(lit.struct <"Span" [Val(kgen.param_decl_ref <"__module$std$span$_SpanIter", 0, "mut"> : lit.struct <"Bool" []>), Origin<Binder(3), Origin>, Ty(kgen.param <Binder<<"__module$std$span$_SpanIter", 2, "T"> ["AnyType"]; ; >>), Origin<Binder(3), Origin>]>)>>]>]: <() -> ()>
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
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_string_String, mojito_symbol: builtin.string "__module$std$string$String", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$floatable$FloatableRaising", "Hashable", "ImplicitlyCopyable", "__module$std$builtin$int$IntableRaising", "__module$std$string$PathLike", "Writable", "Writer">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"std.string", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [<"__copyinit__", "__module$std$string$String.__copyinit__">, <"__deinit__", "__module$std$string$String.__deinit__">, <"__moveinit__", "__module$std$string$String.__moveinit__">], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>, <"write", 1>], [], [<"_InteriorOrigin", kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>)>], kgen.none , <[<"$mut_origin", Inferred, NotVararg, Absent>, <"$_mlir_origin_origin", Inferred, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>] {}>, [Value<"__module$std$string$String._InteriorOrigin", 0>, Origin<"__module$std$string$String._InteriorOrigin", 1, 1, true, Absent>, Origin<"__module$std$string$String._InteriorOrigin", 2, 2, false, Some(1)>]>, mojito.param <lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<Interior<Binder(2), Known("bytes")>, Origin>]> | StructValue<[], mojito.param <lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<Interior<Binder(2), Known("bytes")>, Origin>]> | Apply<"Origin.__init__$ov$" [mojito.param <kgen.type  | TypeShape(lit.struct <"Origin" [Val(kgen.param_decl_ref <"__module$std$string$String._InteriorOrigin", 0, "$mut_origin"> : lit.struct <"Bool" []>), Origin<Interior<Binder(1), Known("bytes")>, Origin>]>)>]>>>>>]>]: <() -> ()>
    {
      ^block319v1():
        lit.struct_field () [] [name: builtin.string "_ptr_or_data", type: builtin.type lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(uint8)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>), Origin<Untracked(lit.origin <Known(true)>), Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_len_or_data", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "_capacity_or_data", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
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
    kgen.generator () [] [builtin_sym_name: builtin.identifier Keeper___init__, mojito_symbol: builtin.string "Keeper.__init__", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"ImplicitlyCopyable", "Deinitable">], kgen.func <builtin.function <(lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Keeper" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>) -> (kgen.none )>, <[OwnedInMem, ByrefResult], <false, false>, <1, Default>>, <[<"pair", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Keeper", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, Known(0)>, kgen.pointer <lit.struct <"Keeper" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>, Known(0)>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>, mojito_body: mojito.body <Absent, [], [], [], []>]: <() -> ()>
    {
      ^block336v1(r2_v58: kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, Known(0)>, r3_v59: kgen.pointer <lit.struct <"Keeper" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>, Known(0)>) !0:
        r1_v60 = pop.load (r2_v58) [] []: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, Known(0)>) -> (lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>)> !1;
        r5_v61 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, Known(0)>)> !2;
        pop.stack_alloc_lifetime_start (r5_v61) [] []: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, Known(0)>) -> ()> !3;
        r6_v62 = kgen.call (r1_v60, r5_v61) [] [callee: kgen.func_symbol <"Tuple.__moveinit__", [Val(mojito.param <kgen.param_list <kgen.type > | ListTabulate<mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(2))>, mojito.param <kgen.type  | Select<[kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, lit.struct <"Bool" []>], kgen.param_index_ref <0, 0> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>>>>), Val(mojito.param <lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>), Val(kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>)]> | Constant(Struct<"TypeList" []>)>)] : kgen.generator <[lit.trait <"Movable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>), Val(kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>)]>], kgen.func <builtin.function <(lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)]>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>) -> (kgen.none )>, <[DeinitMem, ByrefResult], <false, false>, <1, Default>>, <[<"move", Kw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {<Function, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Movable">>}>, [Type<"Tuple", 0, Absent, Absent>, Value<"Tuple", 1>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, Known(0)>) -> (kgen.none )> !4;
        r0_v63 = pop.load (r5_v61) [] []: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, Known(0)>) -> (lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>)> !5;
        pop.stack_alloc_lifetime_end (r5_v61) [] []: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, Known(0)>) -> ()> !6;
        r4_v64 = kgen.struct_gep (r3_v59) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Keeper" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>, Known(0)>) -> (kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, Known(0)>)> !7;
        pop.store (r0_v63, r4_v64) [] []: <(lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Keeper", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>), Ty(lit.struct <"Bool" []>)]>, Known(0)>) -> ()> !8;
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier AddressSpace___init__, mojito_symbol: builtin.string "AddressSpace.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMDLength" []>) -> (lit.struct <"AddressSpace" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"value", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <3: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMDLength" []>) -> (lit.struct <"AddressSpace" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Pointer___init___ov_T_AnyType_kw_to, mojito_symbol: builtin.string "Pointer.__init__$ov$T$AnyType$kw$to", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, lit.struct <"AddressSpace" []>], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, Binder(2) : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>) -> (lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<Binder(2), Origin>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>)>, <[Ref], <false, false>, <0, Default>>, <[<"to", Kw, NotVararg, Absent>] {}>>, <[<"mut", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>, <"address_space", Kw, NotVararg, Value(mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>]>>>>)>] {}>, [Value<"Pointer", 0>, Type<"Pointer", 1, Absent, Absent>, Origin<"Pointer", 2, 2, false, Absent>, Value<"Pointer", 3>]>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, Binder(2) : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>) -> (lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<Binder(2), Origin>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Tuple___getitem_param__, mojito_symbol: builtin.string "Tuple.__getitem_param__", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Binder(2) : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, Known(0)>) -> (lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, kgen.param_decl_ref <"Tuple.__getitem_param__", 2, "idx"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>>)>, Element<Binder(2), Expr(kgen.param_decl_ref <"Tuple.__getitem_param__", 2, "idx"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>, <"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"Tuple.__getitem_param__", 0>, Origin<"Tuple.__getitem_param__", 1, 2, true, Absent>, Value<"Tuple.__getitem_param__", 2>]>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Binder(2) : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, Known(0)>) -> (lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, kgen.param_decl_ref <"Tuple.__getitem_param__", 2, "idx"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>>)>, Element<Binder(2), Expr(kgen.param_decl_ref <"Tuple.__getitem_param__", 2, "idx"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, Known(0)>)>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier Tuple___moveinit__, mojito_symbol: builtin.string "Tuple.__moveinit__", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Movable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>), Val(kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>)]>], kgen.func <builtin.function <(lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)]>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>) -> (kgen.none )>, <[DeinitMem, ByrefResult], <false, false>, <1, Default>>, <[<"move", Kw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {<Function, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Movable">>}>, [Type<"Tuple", 0, Absent, Absent>, Value<"Tuple", 1>]>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)]>, Known(0)>, kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Known(0)>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>, mojito_body: mojito.body <Absent, [], [], [], []>]: <() -> ()>
    {
      ^block337v1(r19_v65: kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)]>, Known(0)>, r20_v66: kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Known(0)>) !9:
        hlcf.comptime_if () [] [conds: builtin.vec [mojito.param <lit.struct <"Bool" []> | PackQuery<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, Predicate<Trivial(Movable), true>>>]]: <() -> ()>
        {
          ^block338v1():
            r24_v67 = kgen.struct_gep (r20_v66) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Known(0)>) -> (kgen.pointer <kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, Known(0)>)> !10;
            r25_v68 = kgen.struct_gep (r19_v65) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)]>, Known(0)>) -> (kgen.pointer <kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, Known(0)>)> !11;
            r0_v69 = pop.load (r25_v68) [] []: <(kgen.pointer <kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, Known(0)>) -> (kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>)> !12;
            r26_v70 = kgen.struct_gep (r20_v66) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Known(0)>) -> (kgen.pointer <kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, Known(0)>)> !13;
            pop.store (r0_v69, r26_v70) [] []: <(kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, kgen.pointer <kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, Known(0)>) -> ()> !14;
            r27_v71 = kgen.struct_gep (r19_v65) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)]>, Known(0)>) -> (kgen.pointer <kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, Known(0)>)> !15;
            hlcf.comptime_yield () [] []: <() -> ()> !16
        }
        
        {
          ^block339v1():
            r1_v72 = kgen.param_constant () [] [value: mojito.param <kgen.none  | Constant(None)>]: <() -> (kgen.none )> !17;
            hlcf.comptime_for () [] [initial: mojito.param <lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]> | Apply<"$comptime$Tuple.__moveinit__$c0" [kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, kgen.param_decl_ref <"Tuple", 1, "Ts"> : lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>), Val(kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>)]>]>>, hasNext: mojito.param <lit.struct <"Bool" []> | Apply<"__module$std$builtin$$stubs$paramfor_has_next" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>, getNextIter: mojito.param <lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_iter" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>, paramDecl: kgen.param_decl <<"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>>, mojito_next_value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>]: <() -> ()>
            {
              ^block340v1():
                hlcf.comptime_if () [] [conds: builtin.vec [mojito.param <lit.struct <"Bool" []> | Apply<"__module$std$builtin$$stubs$paramfor_has_next" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>]]: <() -> ()>
                {
                  ^block341v1():
                    r21_v73 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, Known(0)>)> !18;
                    r22_v74 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>)> !19;
                    r23_v75 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, Known(0)>)> !20;
                    r2_v76 = mojito.pointer_convert (r20_v66) [] []: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !21;
                    r4_v77 = kgen.call (r2_v76) [] [callee: kgen.func_symbol <"Tuple.__getitem_param__", [Val(mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Simd<bool [Bool(true)]>)>), Origin<Local(7579), Origin>, Val(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)] : kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Binder(2) : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, Known(0)>) -> (lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, kgen.param_decl_ref <"Tuple.__getitem_param__", 2, "idx"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>>)>, Element<Binder(2), Expr(kgen.param_decl_ref <"Tuple.__getitem_param__", 2, "idx"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>, <"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"Tuple.__getitem_param__", 0>, Origin<"Tuple.__getitem_param__", 1, 2, true, Absent>, Value<"Tuple.__getitem_param__", 2>]>>, mojito_call: mojito.call <Absent, Absent, [<Some("idx"), false, Some(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>]>]: <(lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>)> !22;
                    pop.stack_alloc_lifetime_start (r21_v73) [] []: <(kgen.pointer <lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()> !23;
                    pop.store (r4_v77, r21_v73) [] []: <(lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()> !24;
                    r28_v78 = pop.load (r21_v73) [] []: <(kgen.pointer <lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> (lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>)> !25;
                    r29_v79 = lit.ref_to_pointer (r28_v78) [] []: <(lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>) -> (kgen.pointer <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Known(0)>)> !26;
                    r6_v80 = mojito.pointer_convert (r29_v79) [] []: <(kgen.pointer <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Known(0)>) -> (lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>)> !27;
                    r7_v81 = kgen.call (r6_v80) [] [callee: kgen.func_symbol <"Pointer.__init__$ov$T$AnyType$kw$to", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)] : kgen.generator <[lit.struct <"Bool" []>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, lit.struct <"AddressSpace" []>], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, Binder(2) : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>) -> (lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<Binder(2), Origin>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>)>, <[Ref], <false, false>, <0, Default>>, <[<"to", Kw, NotVararg, Absent>] {}>>, <[<"mut", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>, <"address_space", Kw, NotVararg, Value(mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>]>>>>)>] {}>, [Value<"Pointer", 0>, Type<"Pointer", 1, Absent, Absent>, Origin<"Pointer", 2, 2, false, Absent>, Value<"Pointer", 3>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !28;
                    pop.stack_alloc_lifetime_start (r22_v74) [] []: <(kgen.pointer <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>) -> ()> !29;
                    pop.store (r7_v81, r22_v74) [] []: <(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, kgen.pointer <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>) -> ()> !30;
                    pop.stack_alloc_lifetime_end (r21_v73) [] []: <(kgen.pointer <lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()> !31;
                    r9_v82 = pop.load (r22_v74) [] []: <(kgen.pointer <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>) -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !32;
                    r10_v83 = mojito.pointer_convert (r19_v65) [] []: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)]>, Known(0)>) -> (lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)]>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !33;
                    r12_v84 = kgen.call (r10_v83) [] [callee: kgen.func_symbol <"Tuple.__getitem_param__", [Val(mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Simd<bool [Bool(true)]>)>), Origin<Local(7580), Origin>, Val(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)] : kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Binder(2) : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, Known(0)>) -> (lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, kgen.param_decl_ref <"Tuple.__getitem_param__", 2, "idx"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>>>)>, Element<Binder(2), Expr(kgen.param_decl_ref <"Tuple.__getitem_param__", 2, "idx"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"Tuple.__getitem_param__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>, <"idx", PosOrKw, NotVararg, Absent>] {}>, [Value<"Tuple.__getitem_param__", 0>, Origin<"Tuple.__getitem_param__", 1, 2, true, Absent>, Value<"Tuple.__getitem_param__", 2>]>>, mojito_call: mojito.call <Absent, Absent, [<Some("idx"), false, Some(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>]>]: <(lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)]>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>)> !34;
                    pop.stack_alloc_lifetime_start (r23_v75) [] []: <(kgen.pointer <lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()> !35;
                    pop.store (r12_v84, r23_v75) [] []: <(lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()> !36;
                    r30_v85 = pop.load (r23_v75) [] []: <(kgen.pointer <lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> (lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>)> !37;
                    r31_v86 = lit.ref_to_pointer (r30_v85) [] []: <(lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>) -> (kgen.pointer <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Known(0)>)> !38;
                    r14_v87 = mojito.pointer_convert (r31_v86) [] []: <(kgen.pointer <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Known(0)>) -> (lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>)> !39;
                    r15_v88 = kgen.call (r14_v87) [] [callee: kgen.func_symbol <"Pointer.__init__$ov$T$AnyType$kw$to", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)] : kgen.generator <[lit.struct <"Bool" []>, lit.trait <"AnyType">, lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, lit.struct <"AddressSpace" []>], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, Binder(2) : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>) -> (lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<Binder(2), Origin>, Val(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)]>)>, <[Ref], <false, false>, <0, Default>>, <[<"to", Kw, NotVararg, Absent>] {}>>, <[<"mut", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>, <"origin", PosOrKw, NotVararg, Absent>, <"address_space", Kw, NotVararg, Value(mojito.param <lit.struct <"AddressSpace" []> | StructValue<["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>], mojito.param <lit.struct <"AddressSpace" []> | Apply<"AddressSpace.__init__" [mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(0)]>)>]>>>>)>] {}>, [Value<"Pointer", 0>, Type<"Pointer", 1, Absent, Absent>, Origin<"Pointer", 2, 2, false, Absent>, Value<"Pointer", 3>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>)> !40;
                    pop.stack_alloc_lifetime_end (r22_v74) [] []: <(kgen.pointer <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, Known(0)>) -> ()> !41;
                    r16_v89 = kgen.call (r9_v82, r15_v88) [] [callee: kgen.func_symbol <"Pointer.unsafe_write_move_from", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Origin<Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>] : kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Pointer.unsafe_write_move_from", 0, "$mut_src"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Pointer.unsafe_write_move_from", 0, "$mut_src"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer.unsafe_write_move_from", 0, "$mut_src"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<Binder(6), Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"src", PosOrKw, NotVararg, Absent>] {}>>, <[<"$mut_src", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_src", Inferred, NotVararg, Absent>, <"$origin_src", Inferred, NotVararg, Absent>] {<Function, And<And<And<Eq<Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>), Value(Bool(true))>, Eq<Expr(mojito.param <lit.struct <"Bool" []> | Op<eq [mojito.param <mojito.index  | Constant(Index(0))>, mojito.param <mojito.index  | Field<mojito.param <lit.struct <"SIMDLength" []> | Field<kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>, "_value">>, "_mlir_value">>]>>), Value(Bool(true))>>, Eq<Expr(kgen.param_decl_ref <"Pointer.unsafe_write_move_from", 0, "$mut_src"> : lit.struct <"Bool" []>), Value(Bool(true))>>, Conforms<Param(<"Pointer", 1, "T">), "Movable">>>}>, [Value<"Pointer.unsafe_write_move_from", 0>, Origin<"Pointer.unsafe_write_move_from", 1, 5, true, Absent>, Origin<"Pointer.unsafe_write_move_from", 2, 6, false, Some(5)>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7579), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>, lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>), Origin<Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)>, Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>) -> (kgen.none )> !42;
                    pop.stack_alloc_lifetime_end (r23_v75) [] []: <(kgen.pointer <lit.ref <kgen.param <Expr(mojito.param <lit.trait <"Movable"> | ListGet<kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>, mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>>>)>, Element<Local(7580), Expr(mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Apply<"__module$std$builtin$$stubs$paramfor_next_value" [mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>))>, kgen.param_decl_ref <"$comptime_for@std/builtin/tuple.mojo:10033..10054", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>]>>)> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()> !43;
                    hlcf.comptime_for_continue () [] []: <() -> ()> !44
                }
                
                {
                  ^block342v1():
                    r32_v90 = kgen.struct_gep (r19_v65) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)]>, Known(0)>) -> (kgen.pointer <kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, Known(0)>)> !45;
                    hlcf.comptime_for_break () [] []: <() -> ()> !46
                } !47;
                hlcf.unreachable () [] []: <() -> ()> !48
            }
            
            {
              ^block343v1():
                hlcf.unreachable () [] []: <() -> ()> !49
            } !50;
            hlcf.comptime_yield () [] []: <() -> ()> !51
        } !52;
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier __module_std_builtin__stubs_paramfor_has_next, mojito_symbol: builtin.string "__module$std$builtin$$stubs$paramfor_has_next", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterator", "Copyable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"__module$std$builtin$$stubs$paramfor_has_next", 0, "IteratorType"> ["__module$std$iter$Iterator", "Copyable"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"it", PosOrKw, NotVararg, Absent>] {}>>, <[<"IteratorType", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$$stubs$paramfor_has_next", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <Binder<<"__module$std$builtin$$stubs$paramfor_has_next", 0, "IteratorType"> ["__module$std$iter$Iterator", "Copyable"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier __module_std_builtin__stubs_paramfor_next_iter, mojito_symbol: builtin.string "__module$std$builtin$$stubs$paramfor_next_iter", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterator", "Copyable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"__module$std$builtin$$stubs$paramfor_next_iter", 0, "IteratorType"> ["__module$std$iter$Iterator", "Copyable"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Binder<<"__module$std$builtin$$stubs$paramfor_next_iter", 0, "IteratorType"> ["__module$std$iter$Iterator", "Copyable"]; ; >>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"it", PosOrKw, NotVararg, Absent>] {}>>, <[<"IteratorType", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$$stubs$paramfor_next_iter", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <Binder<<"__module$std$builtin$$stubs$paramfor_next_iter", 0, "IteratorType"> ["__module$std$iter$Iterator", "Copyable"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Binder<<"__module$std$builtin$$stubs$paramfor_next_iter", 0, "IteratorType"> ["__module$std$iter$Iterator", "Copyable"]; ; >>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier __module_std_builtin__stubs_paramfor_next_value, mojito_symbol: builtin.string "__module$std$builtin$$stubs$paramfor_next_value", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterator", "Copyable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"__module$std$builtin$$stubs$paramfor_next_value", 0, "IteratorType"> ["__module$std$iter$Iterator", "Copyable"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <Binder<<"__module$std$builtin$$stubs$paramfor_next_value", 0, "IteratorType"> ["__module$std$iter$Iterator", "Copyable"]; ; >>, "Element" []>>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"it", PosOrKw, NotVararg, Absent>] {}>>, <[<"IteratorType", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$$stubs$paramfor_next_value", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <Binder<<"__module$std$builtin$$stubs$paramfor_next_value", 0, "IteratorType"> ["__module$std$iter$Iterator", "Copyable"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <Binder<<"__module$std$builtin$$stubs$paramfor_next_value", 0, "IteratorType"> ["__module$std$iter$Iterator", "Copyable"]; ; >>, "Element" []>>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier _comptime_Tuple___moveinit___c0, mojito_symbol: builtin.string "$comptime$Tuple.__moveinit__$c0", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Movable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>), Val(kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>)]>], kgen.func <builtin.function <() -> (lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Type<"Tuple", 0, Absent, Absent>, Value<"Tuple", 1>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>)]>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Pointer_unsafe_write_move_from, mojito_symbol: builtin.string "Pointer.unsafe_write_move_from", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"Pointer.unsafe_write_move_from", 0, "$mut_src"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"Pointer.unsafe_write_move_from", 0, "$mut_src"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer.unsafe_write_move_from", 0, "$mut_src"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<Binder(6), Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"src", PosOrKw, NotVararg, Absent>] {}>>, <[<"$mut_src", Inferred, NotVararg, Absent>, <"$_mlir_origin_$origin_src", Inferred, NotVararg, Absent>, <"$origin_src", Inferred, NotVararg, Absent>] {<Function, And<And<And<Eq<Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>), Value(Bool(true))>, Eq<Expr(mojito.param <lit.struct <"Bool" []> | Op<eq [mojito.param <mojito.index  | Constant(Index(0))>, mojito.param <mojito.index  | Field<mojito.param <lit.struct <"SIMDLength" []> | Field<kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>, "_value">>, "_mlir_value">>]>>), Value(Bool(true))>>, Eq<Expr(kgen.param_decl_ref <"Pointer.unsafe_write_move_from", 0, "$mut_src"> : lit.struct <"Bool" []>), Value(Bool(true))>>, Conforms<Param(<"Pointer", 1, "T">), "Movable">>>}>, [Value<"Pointer.unsafe_write_move_from", 0>, Origin<"Pointer.unsafe_write_move_from", 1, 5, true, Absent>, Origin<"Pointer.unsafe_write_move_from", 2, 6, false, Some(5)>]>, inlineLevel: builtin.integer <1: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>, lit.struct <"Pointer" [Val(kgen.param_decl_ref <"Pointer.unsafe_write_move_from", 0, "$mut_src"> : lit.struct <"Bool" []>), Ty(kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>), Origin<Binder(6), Origin>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": Struct<"SIMDLength" ["_mlir_value": Index(0)]>]>)>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2, r3]]
!1 = @[fused[fused<mojito.span <174, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 21], fused<mojito.span <174, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 21]]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[fused<mojito.span <174, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 21], fused<mojito.span <174, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 21]]], [builtin_given_names = builtin.given_names [r5]]
!3 = @[fused[fused<mojito.span <174, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 21]]], []
!4 = @[fused[fused<mojito.span <174, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 21], fused<mojito.span <174, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 21]]], [builtin_given_names = builtin.given_names [r6]]
!5 = @[fused[fused<mojito.span <174, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 21], fused<mojito.span <174, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 21]]], [builtin_given_names = builtin.given_names [r0]]
!6 = @[fused[fused<mojito.span <174, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 21]]], []
!7 = @[fused[fused<mojito.span <162, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 9], ?]], [builtin_given_names = builtin.given_names [r4]]
!8 = @[fused[fused<mojito.span <162, 178, Absent>>["tuple_field_of_generic.mojo": line: 5, column: 9]]], []
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r19, r20]]
!10 = @[fused[fused<mojito.span <9778, 10135, Absent>>["tuple.mojo": line: 260, column: 9], ?]], [builtin_given_names = builtin.given_names [r24]]
!11 = @[fused[fused<mojito.span <9853, 9865, Absent>>["tuple.mojo": line: 261, column: 28], ?]], [builtin_given_names = builtin.given_names [r25]]
!12 = @[fused[fused<mojito.span <9853, 9865, Absent>>["tuple.mojo": line: 261, column: 28], fused<mojito.span <9853, 9865, Absent>>["tuple.mojo": line: 261, column: 28]]], [builtin_given_names = builtin.given_names [r0]]
!13 = @[fused[fused<mojito.span <9838, 9865, Absent>>["tuple.mojo": line: 261, column: 13], ?]], [builtin_given_names = builtin.given_names [r26]]
!14 = @[fused[fused<mojito.span <9838, 9865, Absent>>["tuple.mojo": line: 261, column: 13]]], []
!15 = @[fused[fused<mojito.span <9838, 9865, Absent>>["tuple.mojo": line: 261, column: 13], ?]], [builtin_given_names = builtin.given_names [r27]]
!16 = @[fused[fused<mojito.span <9778, 10135, Absent>>["tuple.mojo": line: 260, column: 9]]], []
!17 = @[fused[fused<mojito.span <9892, 10002, Absent>>["tuple.mojo": line: 263, column: 55], fused<mojito.span <9892, 10002, Absent>>["tuple.mojo": line: 263, column: 55]]], [builtin_given_names = builtin.given_names [r1]]
!18 = @[fused[fused<mojito.span <10072, 10091, Absent>>["tuple.mojo": line: 267, column: 24], ?]], [builtin_given_names = builtin.given_names [r21]]
!19 = @[fused[fused<mojito.span <10072, 10135, Absent>>["tuple.mojo": line: 267, column: 59], ?]], [builtin_given_names = builtin.given_names [r22]]
!20 = @[fused[fused<mojito.span <10115, 10134, Absent>>["tuple.mojo": line: 267, column: 67], ?]], [builtin_given_names = builtin.given_names [r23]]
!21 = @[fused[fused<mojito.span <10083, 10087, Absent>>["tuple.mojo": line: 267, column: 28], fused<mojito.span <10083, 10087, Absent>>["tuple.mojo": line: 267, column: 28]]], [builtin_given_names = builtin.given_names [r2]]
!22 = @[fused[fused<mojito.span <10083, 10090, Absent>>["tuple.mojo": line: 267, column: 32], fused<mojito.span <10083, 10090, Absent>>["tuple.mojo": line: 267, column: 32]]], [builtin_given_names = builtin.given_names [r4]]
!23 = @[fused[fused<mojito.span <10072, 10091, Absent>>["tuple.mojo": line: 267, column: 24]]], []
!24 = @[fused[fused<mojito.span <10072, 10091, Absent>>["tuple.mojo": line: 267, column: 24]]], []
!25 = @[fused[fused<mojito.span <10083, 10090, Absent>>["tuple.mojo": line: 267, column: 32], ?]], [builtin_given_names = builtin.given_names [r28]]
!26 = @[fused[fused<mojito.span <10083, 10090, Absent>>["tuple.mojo": line: 267, column: 32], ?]], [builtin_given_names = builtin.given_names [r29]]
!27 = @[fused[fused<mojito.span <10083, 10090, Absent>>["tuple.mojo": line: 267, column: 32], fused<mojito.span <10083, 10090, Absent>>["tuple.mojo": line: 267, column: 32]]], [builtin_given_names = builtin.given_names [r6]]
!28 = @[fused[fused<mojito.span <10072, 10091, Absent>>["tuple.mojo": line: 267, column: 24], fused<mojito.span <10072, 10091, Absent>>["tuple.mojo": line: 267, column: 24]]], [builtin_given_names = builtin.given_names [r7]]
!29 = @[fused[fused<mojito.span <10072, 10135, Absent>>["tuple.mojo": line: 267, column: 59]]], []
!30 = @[fused[fused<mojito.span <10072, 10135, Absent>>["tuple.mojo": line: 267, column: 59]]], []
!31 = @[fused[fused<mojito.span <10072, 10135, Absent>>["tuple.mojo": line: 267, column: 59]]], []
!32 = @[fused[fused<mojito.span <10072, 10091, Absent>>["tuple.mojo": line: 267, column: 24], fused<mojito.span <10072, 10091, Absent>>["tuple.mojo": line: 267, column: 24]]], [builtin_given_names = builtin.given_names [r9]]
!33 = @[fused[fused<mojito.span <10126, 10130, Absent>>["tuple.mojo": line: 267, column: 71], fused<mojito.span <10126, 10130, Absent>>["tuple.mojo": line: 267, column: 71]]], [builtin_given_names = builtin.given_names [r10]]
!34 = @[fused[fused<mojito.span <10126, 10133, Absent>>["tuple.mojo": line: 267, column: 75], fused<mojito.span <10126, 10133, Absent>>["tuple.mojo": line: 267, column: 75]]], [builtin_given_names = builtin.given_names [r12]]
!35 = @[fused[fused<mojito.span <10115, 10134, Absent>>["tuple.mojo": line: 267, column: 67]]], []
!36 = @[fused[fused<mojito.span <10115, 10134, Absent>>["tuple.mojo": line: 267, column: 67]]], []
!37 = @[fused[fused<mojito.span <10126, 10133, Absent>>["tuple.mojo": line: 267, column: 75], ?]], [builtin_given_names = builtin.given_names [r30]]
!38 = @[fused[fused<mojito.span <10126, 10133, Absent>>["tuple.mojo": line: 267, column: 75], ?]], [builtin_given_names = builtin.given_names [r31]]
!39 = @[fused[fused<mojito.span <10126, 10133, Absent>>["tuple.mojo": line: 267, column: 75], fused<mojito.span <10126, 10133, Absent>>["tuple.mojo": line: 267, column: 75]]], [builtin_given_names = builtin.given_names [r14]]
!40 = @[fused[fused<mojito.span <10115, 10134, Absent>>["tuple.mojo": line: 267, column: 67], fused<mojito.span <10115, 10134, Absent>>["tuple.mojo": line: 267, column: 67]]], [builtin_given_names = builtin.given_names [r15]]
!41 = @[fused[fused<mojito.span <10072, 10135, Absent>>["tuple.mojo": line: 267, column: 59]]], []
!42 = @[fused[fused<mojito.span <10072, 10135, Absent>>["tuple.mojo": line: 267, column: 59], fused<mojito.span <10072, 10135, Absent>>["tuple.mojo": line: 267, column: 59]]], [builtin_given_names = builtin.given_names [r16]]
!43 = @[fused[fused<mojito.span <10072, 10135, Absent>>["tuple.mojo": line: 267, column: 59]]], []
!44 = @[fused[fused<mojito.span <10033, 10054, Absent>>["tuple.mojo": line: 266, column: 36]]], []
!45 = @[fused[fused<mojito.span <10033, 10054, Absent>>["tuple.mojo": line: 266, column: 36], ?]], [builtin_given_names = builtin.given_names [r32]]
!46 = @[fused[fused<mojito.span <10033, 10054, Absent>>["tuple.mojo": line: 266, column: 36]]], []
!47 = @[fused[fused<mojito.span <10033, 10054, Absent>>["tuple.mojo": line: 266, column: 36]]], []
!48 = @[fused[fused<mojito.span <10033, 10054, Absent>>["tuple.mojo": line: 266, column: 36]]], []
!49 = @[fused[fused<mojito.span <10033, 10054, Absent>>["tuple.mojo": line: 266, column: 36]]], []
!50 = @[fused[fused<mojito.span <10033, 10054, Absent>>["tuple.mojo": line: 266, column: 36]]], []
!51 = @[fused[fused<mojito.span <9778, 10135, Absent>>["tuple.mojo": line: 260, column: 9]]], []
!52 = @[fused[fused<mojito.span <9778, 10135, Absent>>["tuple.mojo": line: 260, column: 9]]], []
