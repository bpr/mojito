builtin.module @main 
  [mojito_artifact_version: mojito.artifact_version <28, 0>]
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
    kgen.generator () [] [builtin_sym_name: builtin.identifier squares, mojito_symbol: builtin.string "squares", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block18v1():
        r0_v0 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !0;
        r1_v1 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(100))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !1;
        r2_v2 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
        r11_v3 = hlcf.loop (r0_v0, r0_v0) [] [label: builtin.string "loop<0>"]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block19v1(r3_v4: kgen.simd <Known(1), Known(int)>, r4_v5: kgen.simd <Known(1), Known(int)>) !3:
            r5_v6 = pop.cmp (r4_v5, r1_v1) [] [pred: kgen.cmp_pred <Lt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !4;
            hlcf.if (r5_v6) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block20v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block21v1():
                hlcf.break (r3_v4) [] [label: builtin.string "loop<0>"]: <(kgen.simd <Known(1), Known(int)>) -> ()>
            };
            r6_v7 = pop.mul (r4_v5, r4_v5) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
            r7_v8 = pop.add (r3_v4, r6_v7) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !6;
            r8_v9 = pop.add (r4_v5, r2_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !7;
            hlcf.continue (r7_v8, r8_v9) [] [label: builtin.string "loop<0>"]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> ()>
        } !8;
        hlcf.return r11_v3
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block22v1():
        r0_v10 = kgen.call () [] [callee: kgen.func_symbol <"squares", [] : kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (kgen.simd <Known(1), Known(int)>)> !9;
        r1_v11 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(328350))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !10;
        r2_v12 = pop.sub (r0_v10, r1_v11) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !11;
        r3_v13 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(-7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !12;
        r4_v14 = pop.abs (r3_v13) [] []: <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !13;
        r5_v15 = pop.neg (r4_v14) [] []: <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !14;
        r6_v16 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !15;
        r8_v17 = pop.floordiv (r5_v15, r6_v16) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !16;
        r7_v18 = pop.floordiv (r8_v17, r2_v12) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !17;
        hlcf.return r7_v18
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3, r4]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
