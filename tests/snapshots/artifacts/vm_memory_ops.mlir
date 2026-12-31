builtin.module @main 
  [mojito_artifact_version: mojito.artifact_version <27, 0>]
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bool, mojito_symbol: builtin.string "Bool", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$enum$like$EnumLike", "Floatable", "Hashable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.bool", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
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
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Pair, mojito_symbol: builtin.string "Pair", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"memory", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block18v1():
        lit.struct_field () [] [name: builtin.string "a", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "b", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block19v1():
            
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
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Pair___init__, mojito_symbol: builtin.string "Pair.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>) -> (kgen.none )>, <[Unspelled, Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Pair" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"a", false>, <"b", false>, <"self", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block26v1(s0_v0: lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, s2_v2: lit.ref <lit.struct <"Pair" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v3 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !1;
        v4 = lit.ref_struct_ger (s2_v2) [] [field: builtin.string "a"]: <(lit.ref <lit.struct <"Pair" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        lit.ref_store (r0_v3, v4) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(kgen.simd <Known(1), Known(int)>, lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r1_v5 = lit.ref_load (s1_v1) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        v6 = lit.ref_struct_ger (s2_v2) [] [field: builtin.string "b"]: <(lit.ref <lit.struct <"Pair" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        lit.ref_store (r1_v5, v6) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(kgen.simd <Known(1), Known(int)>, lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier bump, mojito_symbol: builtin.string "bump", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"by", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"x", false>, <"by", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block27v1(s0_v7: lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, s1_v8: lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !3:
        r0_v9 = lit.ref_load (s0_v7) [] [mojito_place: mojito.place <Some(kgen.simd <Known(1), Known(int)>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        r1_v10 = lit.ref_load (s1_v8) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r2_v11 = pop.add (r0_v9, r1_v10) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !6;
        lit.ref_store (r2_v11, s0_v7) [] [mojito_place: mojito.place <Some(kgen.simd <Known(1), Known(int)>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(kgen.simd <Known(1), Known(int)>, lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block28v1():
        s0_v12 = lit.var_decl () [] [mojito_var: mojito.var <"a", false>]: <() -> (lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !7;
        s1_v13 = lit.var_decl () [] [mojito_var: mojito.var <"pair", false>]: <() -> (lit.ref <lit.struct <"Pair" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !8;
        r0_v14 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(3))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !9;
        lit.ref_store (r0_v14, s0_v12) [] [mojito_var_store: mojito.var_store <Some(kgen.simd <Known(1), Known(int)>), false>]: <(kgen.simd <Known(1), Known(int)>, lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r1_v15 = mojito.ref_make (s0_v12) [] [mojito_place: mojito.place <Some(kgen.simd <Known(1), Known(int)>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !10;
        r2_v16 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(5))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !11;
        r3_v17 = kgen.call (r1_v15, r2_v16) [] [callee: kgen.func_symbol <"bump", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"by", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.none )> !12;
        r4_v18 = lit.ref_load (r1_v15) [] []: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !13;
        r5_v19 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(16))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !14;
        r6_v20 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(8))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !15;
        r7_v21 = pop.external_call (r5_v19, r6_v20) [] [func: mojito.param <kgen.string  | Constant(KgenString("mjrt_alloc"))>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_union [] : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(0))>]>)>]>)>)]>)> !16;
        r8_v22 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !17;
        r17_v23 = mojito.pointer_convert (r7_v21) [] []: <(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_union [] : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(0))>]>)>]>)>)]>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !18;
        r9_v24 = pop.offset (r17_v23, r8_v22) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !19;
        r10_v25 = mojito.pointer_convert (r9_v24) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !20;
        lit.ref_store (r4_v18, r10_v25) [] []: <(kgen.simd <Known(1), Known(int)>, lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r11_v26 = lit.ref_load (r10_v25) [] []: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !21;
        pop.external_call (r7_v21) [] [func: mojito.param <kgen.string  | Constant(KgenString("mjrt_free"))>]: <(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(kgen.simd <Known(1), Known(int)>), Origin<lit.origin_union [] : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(0))>]>)>]>)>)]>) -> ()>;
        r12_v27 = kgen.param_constant () [] [value: mojito.param <kgen.none  | Constant(None)>]: <() -> (kgen.none )> !22;
        r13_v28 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(8))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !23;
        r14_v29 = pop.sub (r11_v26, r13_v28) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !24;
        r18_v30 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !25;
        r19_v31 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(40))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !26;
        r20_v32 = kgen.call (r18_v30, r19_v31) [] [callee: kgen.func_symbol <"Pair.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>) -> (kgen.none )>, <[Unspelled, Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Pair" []>)> !27;
        lit.ref_store (r20_v32, s1_v13) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Pair" []>), false>]: <(lit.struct <"Pair" []>, lit.ref <lit.struct <"Pair" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        v33 = lit.ref_struct_ger (s1_v13) [] [field: builtin.string "b"]: <(lit.ref <lit.struct <"Pair" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        r21_v34 = lit.ref_load (v33) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !28;
        r22_v35 = pop.sub (r21_v34, r19_v31) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !29;
        r23_v36 = pop.add (r14_v29, r22_v35) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !30;
        r15_v37 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !31;
        r16_v38 = pop.floordiv (r15_v37, r23_v36) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !32;
        hlcf.return r16_v38
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1, s2]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!3 = [builtin_given_names = builtin.given_names [s0, s1]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!7 = [builtin_given_names = builtin.given_names [s0]]
!8 = [builtin_given_names = builtin.given_names [s1]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!20 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r10]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!23 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!24 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!25 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!26 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r19]]
!27 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r20]]
!28 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r21]]
!29 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r22]]
!30 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r23]]
!31 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!32 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
