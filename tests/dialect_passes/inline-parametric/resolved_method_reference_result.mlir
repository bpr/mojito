builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_Iterator, mojito_symbol: builtin.string "__module$std$iter$Iterator", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterator">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$Iterator", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable", "Movable"]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___next___ov_, mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, <[Mut], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, sourceName: builtin.string "__next__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block3v1(v0: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_bounds_ov_, mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>)]>)>, sourceName: builtin.string "bounds", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block4v1(v1: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Ones, mojito_symbol: builtin.string "Ones", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"__module$std$iter$Iterator">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"d1", [[Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block5v1():
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Ones", 0, "Element"> : kgen.type >, value: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block6v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block7v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block8v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block9v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block10v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block11v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block12v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$iter$Iterator"]: <() -> ()>
        {
          ^block13v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", value: builtin.string "Ones.__next__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", value: builtin.string "Ones.bounds"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_StopIteration, mojito_symbol: builtin.string "__module$std$iter$StopIteration", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.iter", [[Bool(true)], [Bool(true)]], [], [], false, [<"write_to", 1>], [], []>]: <() -> ()>
    {
      ^block14v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block15v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "__module$std$iter$StopIteration.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block16v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block17v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block18v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block19v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block20v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block21v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Writable"]: <() -> ()>
        {
          ^block22v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$iter$StopIteration.write_repr_to"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "__module$std$iter$StopIteration.write_to$ov$Some$u5B$Writer$u5D$$Writer"]: <() -> ()>
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Ones___next__, mojito_symbol: builtin.string "Ones.__next__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>)>, <[Mut], <false, true>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block23v1(r1_v2: kgen.pointer <lit.struct <"Ones" []>, Known(0)>) !0:
        r2_v3 = kgen.struct_gep (r1_v2) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !1;
        r0_v4 = mojito.pointer_convert (r2_v3) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !2;
        hlcf.return r0_v4
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Ones___init__, mojito_symbol: builtin.string "Ones.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"Ones" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block24v1(r1_v5: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, r3_v6: kgen.pointer <lit.struct <"Ones" []>, Known(0)>) !3:
        r4_v7 = kgen.struct_gep (r3_v6) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !4;
        pop.store (r1_v5, r4_v7) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()> !5;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier take, mojito_symbol: builtin.string "take", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterator">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"__module$std$iter$StopIteration" []>) -> (kgen.param <Assoc<kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, "Element" []>>)>, <[Mut, ByrefError], <true, false>, <1, Default>>, <[<"it", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[<"I", PosOrKw, NotVararg, Absent>] {}>, [Type<"take", 0, Absent, Absent>]>, inlineLevel: builtin.integer <1: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, Known(0)>) -> (kgen.param <Assoc<kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, "Element" []>>)>, mojito_body: mojito.body <Some(5), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block25v1(r4_v8: kgen.pointer <kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, Known(0)>) !6:
        r5_v9 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>)> !7;
        r0_v10 = mojito.pointer_convert (r4_v8) [] []: <(kgen.pointer <kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !8;
        r3_v11, r1_v12 = kgen.call_param (r0_v10, r5_v9) [] [callee: kgen.get_witness <kgen.type <kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>> : kgen.type , "__module$std$iter$Iterator", "__trait_dispatch.__next__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, <[Mut], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, CopyIteratorReference(Absent), true, Some(Mut), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.param <Assoc<kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, "Element" []>>)> !9;
        hlcf.if (r3_v11) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block26v1():
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block27v1():
            hlcf.yield () [] []: <() -> ()>
        } !10;
        hlcf.return r1_v12
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier run, mojito_symbol: builtin.string "run", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"__module$std$iter$StopIteration" []>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)>, mojito_body: mojito.body <Some(9), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block28v1():
        r2_v13 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(7))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !11;
        r8_v14 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Ones" []>, Known(0)>)> !12;
        r9_v15 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>)> !13;
        r10_v16 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Ones" []>, Known(0)>)> !14;
        pop.stack_alloc_lifetime_start (r10_v16) [] []: <(kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> ()> !15;
        r11_v17 = kgen.call (r2_v13, r10_v16) [] [callee: kgen.func_symbol <"Ones.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"Ones" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> (kgen.none )> !16;
        r3_v18 = pop.load (r10_v16) [] []: <(kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> (lit.struct <"Ones" []>)> !17;
        pop.stack_alloc_lifetime_end (r10_v16) [] []: <(kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> ()> !18;
        pop.stack_alloc_lifetime_start (r8_v14) [] []: <(kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> ()> !19;
        pop.store (r3_v18, r8_v14) [] []: <(lit.struct <"Ones" []>, kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> ()> !20;
        r4_v19 = mojito.pointer_convert (r8_v14) [] []: <(kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> (lit.ref <lit.struct <"Ones" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !21;
        r7_v20, r5_v21 = kgen.call (r4_v19, r9_v15) [] [callee: kgen.func_symbol <"take", [Ty(lit.struct <"Ones" []>)] : kgen.generator <[lit.trait <"__module$std$iter$Iterator">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"__module$std$iter$StopIteration" []>) -> (kgen.param <Assoc<kgen.param <Binder<<"take", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, "Element" []>>)>, <[Mut, ByrefError], <true, false>, <1, Default>>, <[<"it", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[<"I", PosOrKw, NotVararg, Absent>] {}>, [Type<"take", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Ones" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.struct <"__module$std$iter$StopIteration" []>, Known(0)>) -> (lit.struct <"Bool" []>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !22;
        pop.stack_alloc_lifetime_end (r8_v14) [] []: <(kgen.pointer <lit.struct <"Ones" []>, Known(0)>) -> ()> !23;
        hlcf.if (r7_v20) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block29v1():
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block30v1():
            hlcf.yield () [] []: <() -> ()>
        } !24;
        hlcf.return r5_v21
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r1]]
!1 = @[fused[fused<mojito.span <144, 150, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r2]]
!2 = @[fused[fused<mojito.span <144, 150, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], fused<mojito.span <144, 150, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1, r3]]
!4 = @[fused[fused<mojito.span <0, 150, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r4]]
!5 = @[fused[fused<mojito.span <0, 150, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], []
!6 = @[fused[?]], [builtin_given_names = builtin.given_names [r4]]
!7 = @[fused[fused<mojito.span <247, 260, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r5]]
!8 = @[fused[fused<mojito.span <247, 249, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], fused<mojito.span <247, 249, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!9 = @[fused[fused<mojito.span <247, 260, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], fused<mojito.span <247, 260, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], fused<mojito.span <247, 260, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3, r1]]
!10 = @[fused[fused<mojito.span <247, 260, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], []
!11 = @[fused[fused<mojito.span <319, 320, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], fused<mojito.span <319, 320, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!12 = @[name: "o", loc: (fused[fused<mojito.span <314, 321, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r8]]
!13 = @[fused[fused<mojito.span <333, 340, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r9]]
!14 = @[fused[fused<mojito.span <314, 321, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], fused<mojito.span <314, 321, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!15 = @[fused[fused<mojito.span <314, 321, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], []
!16 = @[fused[fused<mojito.span <314, 321, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], fused<mojito.span <314, 321, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!17 = @[fused[fused<mojito.span <314, 321, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], fused<mojito.span <314, 321, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!18 = @[fused[fused<mojito.span <314, 321, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], []
!19 = @[fused[fused<mojito.span <314, 321, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], []
!20 = @[fused[fused<mojito.span <314, 321, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], []
!21 = @[fused[fused<mojito.span <338, 339, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], fused<mojito.span <338, 339, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!22 = @[fused[fused<mojito.span <333, 340, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], fused<mojito.span <333, 340, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0], fused<mojito.span <333, 340, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7, r5]]
!23 = @[fused[fused<mojito.span <333, 340, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], []
!24 = @[fused[fused<mojito.span <333, 340, Absent>>["resolved_method_reference_result.mojo": line: 0, column: 0]]], []
