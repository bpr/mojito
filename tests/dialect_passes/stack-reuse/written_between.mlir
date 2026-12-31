builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bool, mojito_symbol: builtin.string "Bool", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$enum$like$EnumLike", "Floatable", "Hashable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.bool", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Known(1), Known(bool)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 0, "MAX"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 1, "MIN"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 2, "__unsafe_is_trivially_copyable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 3, "__unsafe_is_trivially_deinitable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 4, "__unsafe_is_trivially_movable"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 5, "_enum_case_names"> : mojito.meta_tuple <(kgen.string , kgen.string )>>, value: mojito.param <mojito.meta_tuple <(kgen.string , kgen.string )> | Constant(Tuple[mojito.param <kgen.string  | Constant(KgenString("False"))>, mojito.param <kgen.string  | Constant(KgenString("True"))>])>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 6, "_enum_case_types"> : mojito.meta_tuple <(kgen.type , kgen.type )>>, value: mojito.param <mojito.meta_tuple <(kgen.type , kgen.type )> | Constant(Tuple[mojito.param <kgen.type  | Constant(Type(kgen.none ))>, mojito.param <kgen.type  | Constant(Type(kgen.none ))>])>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 7, "_enum_is_exhaustive"> : lit.struct <"Bool" []>>, value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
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
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ge__$ov$Self", value: builtin.string "Bool.__ge__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__gt__$ov$Self", value: builtin.string "Bool.__gt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__le__$ov$Self", value: builtin.string "Bool.__le__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__lt__$ov$Self", value: builtin.string "Bool.__lt__"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.__ne__$ov$Self", value: builtin.string "Bool.__ne__"]: <() -> ()>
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
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_repr_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_repr_to"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.write_to$ov$Some$u5B$Writer$u5D$$Writer", value: builtin.string "Bool.write_to"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "__module$std$builtin$enum$like$EnumLike"]: <() -> ()>
        {
          ^block17v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._get_enum_discriminant$ov$", value: builtin.string "Bool._get_enum_discriminant"]: <() -> ()>;
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch._unsafe_get_enum_payload$ov$$ct$id", value: builtin.string "Bool._unsafe_get_enum_payload"]: <() -> ()>
        }
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier written_between, mojito_symbol: builtin.string "written_between", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block18v1(r7_v0: kgen.simd <Known(1), Known(int)>) !0:
        r8_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r8_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r7_v0, r8_v1) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r9_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !2;
        r10_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !3;
        r0_v4 = pop.load (r8_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        pop.stack_alloc_lifetime_start (r9_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r0_v4, r9_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r1_v5 = pop.load (r9_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        pop.stack_alloc_lifetime_start (r10_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r1_v5, r10_v3) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r5_v6 = pop.load (r8_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !6;
        r6_v7 = pop.add (r5_v6, r0_v4) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !7;
        pop.stack_alloc_lifetime_start (r9_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r6_v7, r9_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r2_v8 = pop.load (r10_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
        r3_v9 = pop.load (r9_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        r4_v10 = pop.add (r2_v8, r3_v9) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !10;
        hlcf.return r4_v10
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r7]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r8]]
!2 = @[name: "a", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r9]]
!3 = @[name: "b", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r10]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
