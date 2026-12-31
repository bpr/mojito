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
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block18v1():
        r0_v0 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !0;
        r1_v1 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !1;
        r2_v2 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
        r3_v3 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !3;
        r4_v4 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(3))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !4;
        r5_v5 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int32)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int32)>)> !5;
        r6_v6 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int32)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int32)>)> !6;
        r7_v7 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int32)> | Constant(Int(3))>]: <() -> (kgen.simd <Known(1), Known(int32)>)> !7;
        r8_v8 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int32)> | Constant(Int(4))>]: <() -> (kgen.simd <Known(1), Known(int32)>)> !8;
        r84_v9 = pop.simd_splat (r5_v5) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)> !9;
        r85_v10 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !10;
        r88_v11 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !11;
        r86_v12 = pop.simd_insertelement (r84_v9, r6_v6, r88_v11) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(int32)>)> !12;
        r87_v13 = pop.simd_insertelement (r86_v12, r7_v7, r85_v10) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(int32)>)> !13;
        r9_v14 = pop.simd_insertelement (r87_v13, r8_v8, r4_v4) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(int32)>)> !14;
        r10_v15 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int32)> | Constant(Int(10))>]: <() -> (kgen.simd <Known(1), Known(int32)>)> !15;
        r11_v16 = pop.simd_splat (r10_v15) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)> !16;
        r12_v17 = pop.cast (r9_v14) [] []: <(kgen.simd <Known(4), Known(int32)>) -> (kgen.simd <Known(4), Known(float32)>)> !17;
        r13_v18 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(float32)> | Constant(Float(4612811918334230528))>]: <() -> (kgen.simd <Known(1), Known(float32)>)> !18;
        r14_v19 = pop.simd_splat (r13_v18) [] []: <(kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)> !19;
        r15_v20 = pop.mul (r12_v17, r14_v19) [] []: <(kgen.simd <Known(4), Known(float32)>, kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(float32)>)> !20;
        r16_v21 = pop.cast (r15_v20) [] []: <(kgen.simd <Known(4), Known(float32)>) -> (kgen.simd <Known(4), Known(int32)>)> !21;
        r17_v22 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int32)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int32)>)> !22;
        r18_v23 = pop.simd_splat (r17_v22) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)> !23;
        r19_v24 = pop.cmp (r9_v14, r18_v23) [] [pred: kgen.cmp_pred <Gt>]: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(4), Known(int32)>) -> (kgen.simd <Known(4), Known(bool)>)> !24;
        r20_v25 = pop.simd_select (r19_v24, r9_v14, r11_v16) [] []: <(kgen.simd <Known(4), Known(bool)>, kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(4), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)> !25;
        r21_v26 = pop.simd_shuffle (r20_v25, r16_v21) [] [mask: mojito.param <pop.array <Known(4), mojito.index > | Constant(PopArray<mojito.index  [mojito.param <mojito.index  | Constant(Index(7))>, mojito.param <mojito.index  | Constant(Index(2))>, mojito.param <mojito.index  | Constant(Index(0))>, mojito.param <mojito.index  | Constant(Index(5))>]>)>]: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(4), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)> !26;
        r22_v27 = pop.simd_extractelement (r21_v26, r3_v3) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int32)>)> !27;
        r23_v28 = pop.cast (r22_v27) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int)>)> !28;
        r24_v29 = pop.simd_insertelement (r21_v26, r22_v27, r4_v4) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(int32)>)> !29;
        r25_v30 = pop.simd_extractelement (r24_v29, r4_v4) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int32)>)> !30;
        r26_v31 = pop.cast (r25_v30) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int)>)> !31;
        r27_v32 = pop.simd_extractelement (r16_v21, r2_v2) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int32)>)> !32;
        r28_v33 = pop.cast (r27_v32) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int)>)> !33;
        r29_v34 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !34;
        r30_v35 = pop.simd_extractelement (r15_v20, r29_v34) [] []: <(kgen.simd <Known(4), Known(float32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(float32)>)> !35;
        r31_v36 = pop.cast (r30_v35) [] []: <(kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(1), Known(int)>)> !36;
        r32_v37 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Bool(true))>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !37;
        r33_v38 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Bool(false))>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !38;
        r34_v39 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Bool(true))>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !39;
        r35_v40 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Bool(true))>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !40;
        r36_v41 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Bool(false))>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !41;
        r37_v42 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Bool(false))>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !42;
        r38_v43 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Bool(false))>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !43;
        r39_v44 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Bool(true))>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !44;
        r89_v45 = pop.simd_splat (r33_v38) [] []: <(kgen.simd <Known(1), Known(bool)>) -> (kgen.simd <Known(8), Known(bool)>)> !45;
        r90_v46 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !46;
        r91_v47 = pop.simd_insertelement (r89_v45, r32_v37, r1_v1) [] []: <(kgen.simd <Known(8), Known(bool)>, kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(8), Known(bool)>)> !47;
        r92_v48 = pop.simd_insertelement (r91_v47, r34_v39, r85_v10) [] []: <(kgen.simd <Known(8), Known(bool)>, kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(8), Known(bool)>)> !48;
        r93_v49 = pop.simd_insertelement (r92_v48, r35_v40, r4_v4) [] []: <(kgen.simd <Known(8), Known(bool)>, kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(8), Known(bool)>)> !49;
        r40_v50 = pop.simd_insertelement (r93_v49, r39_v44, r90_v46) [] []: <(kgen.simd <Known(8), Known(bool)>, kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(8), Known(bool)>)> !50;
        r41_v51 = pop.bitcast (r40_v50) [] []: <(kgen.simd <Known(8), Known(bool)>) -> (kgen.simd <Known(1), Known(uint8)>)> !51;
        r42_v52 = pop.cast (r41_v51) [] []: <(kgen.simd <Known(1), Known(uint8)>) -> (kgen.simd <Known(1), Known(int)>)> !52;
        r43_v53 = pop.bitcast (r41_v51) [] []: <(kgen.simd <Known(1), Known(uint8)>) -> (kgen.simd <Known(8), Known(bool)>)> !53;
        r44_v54 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !54;
        r45_v55 = pop.simd_extractelement (r43_v53, r44_v54) [] []: <(kgen.simd <Known(8), Known(bool)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(bool)>)> !55;
        r46_v56 = pop.select (r45_v55, r0_v0, r1_v1) [] []: <(kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !56;
        r47_v57 = pop.simd_reduce_and (r43_v53) [] []: <(kgen.simd <Known(8), Known(bool)>) -> (kgen.simd <Known(1), Known(bool)>)> !57;
        r48_v58 = pop.select (r47_v57, r0_v0, r1_v1) [] []: <(kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !58;
        r49_v59 = pop.simd_reduce_or (r19_v24) [] []: <(kgen.simd <Known(4), Known(bool)>) -> (kgen.simd <Known(1), Known(bool)>)> !59;
        r50_v60 = pop.select (r49_v59, r0_v0, r1_v1) [] []: <(kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !60;
        r51_v61 = pop.call_llvm_intrinsic (r24_v29) [] [intrin: mojito.param <kgen.string  | Constant(KgenString("llvm.vector.reduce.smax"))>, hasSideEffects: builtin.integer <0: i1>]: <(kgen.simd <Known(4), Known(int32)>) -> (kgen.simd <Known(1), Known(int32)>)> !61;
        r52_v62 = pop.cast (r51_v61) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int)>)> !62;
        r53_v63 = pop.call_llvm_intrinsic (r24_v29) [] [intrin: mojito.param <kgen.string  | Constant(KgenString("llvm.ctpop"))>, hasSideEffects: builtin.integer <0: i1>]: <(kgen.simd <Known(4), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)> !63;
        r54_v64 = pop.simd_extractelement (r53_v63, r3_v3) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int32)>)> !64;
        r55_v65 = pop.cast (r54_v64) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int)>)> !65;
        r56_v66 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Bool(false))>]: <() -> (kgen.simd <Known(1), Known(bool)>)> !66;
        r57_v67 = pop.call_llvm_intrinsic (r0_v0, r56_v66) [] [intrin: mojito.param <kgen.string  | Constant(KgenString("llvm.ctlz"))>, hasSideEffects: builtin.integer <0: i1>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(bool)>) -> (kgen.simd <Known(1), Known(int)>)> !67;
        r58_v68 = pop.call_llvm_intrinsic (r24_v29) [] [intrin: mojito.param <kgen.string  | Constant(KgenString("llvm.vector.deinterleave2"))>, hasSideEffects: builtin.integer <0: i1>]: <(kgen.simd <Known(4), Known(int32)>) -> (kgen.struct <(kgen.simd <Known(2), Known(int32)>, kgen.simd <Known(2), Known(int32)>)>)> !68;
        r59_v69 = kgen.struct_extract (r58_v68) [] [index: mojito.param <mojito.index  | Constant(Int(1))>]: <(kgen.struct <(kgen.simd <Known(2), Known(int32)>, kgen.simd <Known(2), Known(int32)>)>) -> (kgen.simd <Known(2), Known(int32)>)> !69;
        r60_v70 = pop.simd_extractelement (r59_v69, r2_v2) [] []: <(kgen.simd <Known(2), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int32)>)> !70;
        r61_v71 = pop.cast (r60_v70) [] []: <(kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int)>)> !71;
        r62_v72 = pop.cast_to_builtin (r3_v3) [] []: <(kgen.simd <Known(1), Known(int)>) -> (mojito.index )> !72;
        r63_v73 = pop.cast_from_builtin (r62_v72) [] []: <(mojito.index ) -> (kgen.simd <Known(1), Known(int)>)> !73;
        r64_v74 = kgen.is_run_in_comptime_interpreter () [] []: <() -> (lit.struct <"Bool" []>)> !74;
        r65_v75 = mojito.field_get (r64_v74) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(bool)>)> !75;
        r66_v76 = pop.select (r65_v75, r0_v0, r1_v1) [] []: <(kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !76;
        r67_v77 = pop.add (r1_v1, r23_v28) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !77;
        r68_v78 = pop.add (r67_v77, r26_v31) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !78;
        r69_v79 = pop.add (r68_v78, r28_v33) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !79;
        r70_v80 = pop.add (r69_v79, r31_v36) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !80;
        r71_v81 = pop.add (r70_v80, r42_v52) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !81;
        r72_v82 = pop.add (r71_v81, r46_v56) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !82;
        r73_v83 = pop.add (r72_v82, r48_v58) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !83;
        r74_v84 = pop.add (r73_v83, r50_v60) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !84;
        r75_v85 = pop.add (r74_v84, r52_v62) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !85;
        r76_v86 = pop.add (r75_v85, r55_v65) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !86;
        r77_v87 = pop.add (r76_v86, r57_v67) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !87;
        r78_v88 = pop.add (r77_v87, r61_v71) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !88;
        r79_v89 = pop.add (r78_v88, r63_v73) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !89;
        r80_v90 = pop.add (r79_v89, r66_v76) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !90;
        r81_v91 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(237))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !91;
        r82_v92 = pop.sub (r80_v90, r81_v91) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !92;
        r83_v93 = pop.floordiv (r0_v0, r82_v92) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !93;
        hlcf.return r83_v93
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r84]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r85]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r88]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r86]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r87]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r10]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!20 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!23 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!24 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r19]]
!25 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r20]]
!26 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r21]]
!27 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r22]]
!28 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r23]]
!29 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r24]]
!30 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r25]]
!31 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r26]]
!32 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r27]]
!33 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r28]]
!34 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r29]]
!35 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r30]]
!36 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r31]]
!37 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r32]]
!38 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r33]]
!39 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r34]]
!40 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r35]]
!41 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r36]]
!42 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r37]]
!43 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r38]]
!44 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r39]]
!45 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r89]]
!46 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r90]]
!47 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r91]]
!48 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r92]]
!49 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r93]]
!50 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r40]]
!51 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r41]]
!52 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r42]]
!53 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r43]]
!54 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r44]]
!55 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r45]]
!56 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r46]]
!57 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r47]]
!58 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r48]]
!59 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r49]]
!60 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r50]]
!61 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r51]]
!62 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r52]]
!63 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r53]]
!64 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r54]]
!65 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r55]]
!66 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r56]]
!67 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r57]]
!68 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r58]]
!69 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r59]]
!70 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r60]]
!71 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r61]]
!72 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r62]]
!73 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r63]]
!74 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r64]]
!75 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r65]]
!76 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r66]]
!77 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r67]]
!78 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r68]]
!79 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r69]]
!80 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r70]]
!81 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r71]]
!82 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r72]]
!83 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r73]]
!84 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r74]]
!85 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r75]]
!86 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r76]]
!87 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r77]]
!88 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r78]]
!89 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r79]]
!90 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r80]]
!91 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r81]]
!92 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r82]]
!93 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r83]]
