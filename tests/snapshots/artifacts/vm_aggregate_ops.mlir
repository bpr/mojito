builtin.module @main 
  [mojito_artifact_version: mojito.artifact_version <2, 0>]
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bool, mojito_symbol: builtin.string "Bool", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$enum$like$EnumLike", "Floatable", "Hashable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.builtin.bool", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Known(1), Known(bool)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 0, "MAX"> : lit.struct <"Bool" []>>, value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 1, "MIN"> : lit.struct <"Bool" []>>, value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(false))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 2, "__unsafe_is_trivially_copyable"> : lit.struct <"Bool" []>>, value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 3, "__unsafe_is_trivially_deinitable"> : lit.struct <"Bool" []>>, value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 4, "__unsafe_is_trivially_movable"> : lit.struct <"Bool" []>>, value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 5, "_enum_is_exhaustive"> : lit.struct <"Bool" []>>, value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Bool", 6, "_sum_case_names"> : mojito.meta_tuple <(kgen.string , kgen.string )>>, value: kgen.param_expr <mojito.meta_tuple <(kgen.string , kgen.string )> | Constant(Tuple[KgenString("False"), KgenString("True")])>]: <() -> ()>;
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
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Pair, mojito_symbol: builtin.string "Pair", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"RegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"memory", [[Bool(true)]], [<"__copyinit__", "Pair.__copyinit__">, <"__moveinit__", "Pair.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block23v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block24v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Pair___copyinit__, mojito_symbol: builtin.string "Pair.__copyinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Pair" []>) -> (lit.struct <"Pair" []>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"other", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Pair" []>)>, mojito_slots: mojito.slots <[<"other", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block25v1(s0_v0: lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"self", false>]: <() -> (lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !1;
        v2 = lit.ref_struct_ger (s0_v0) [] [field: builtin.string "a"]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        r0_v3 = lit.ref_load (v2) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        r1_v4 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !3;
        r2_v5 = pop.add (r0_v3, r1_v4) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        v6 = lit.ref_struct_ger (s1_v1) [] [field: builtin.string "a"]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        lit.ref_store (r2_v5, v6) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(kgen.simd <Known(1), Known(int)>, lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        v7 = lit.ref_struct_ger (s0_v0) [] [field: builtin.string "b"]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        r3_v8 = lit.ref_load (v7) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        v9 = lit.ref_struct_ger (s1_v1) [] [field: builtin.string "b"]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        lit.ref_store (r3_v8, v9) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(kgen.simd <Known(1), Known(int)>, lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r4_v10 = lit.load_consume (s1_v1) [] [mojito_var_use: mojito.var_use <Forward, Absent>]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Pair" []>)> !6;
        hlcf.return r4_v10
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Pair___moveinit__, mojito_symbol: builtin.string "Pair.__moveinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Pair" []>) -> (lit.struct <"Pair" []>)>, <[DeinitMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"take", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Pair" []>)>, mojito_slots: mojito.slots <[<"take", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block26v1(s0_v11: lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !7:
        s1_v12 = lit.var_decl () [] [mojito_var: mojito.var <"self", false>]: <() -> (lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !8;
        v13 = lit.ref_struct_ger (s0_v11) [] [field: builtin.string "a"]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        r0_v14 = lit.ref_load (v13) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        r1_v15 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(10))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !10;
        r2_v16 = pop.add (r0_v14, r1_v15) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !11;
        v17 = lit.ref_struct_ger (s1_v12) [] [field: builtin.string "a"]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        lit.ref_store (r2_v16, v17) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(kgen.simd <Known(1), Known(int)>, lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        v18 = lit.ref_struct_ger (s0_v11) [] [field: builtin.string "b"]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        r3_v19 = lit.ref_load (v18) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !12;
        v20 = lit.ref_struct_ger (s1_v12) [] [field: builtin.string "b"]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        lit.ref_store (r3_v19, v20) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(kgen.simd <Known(1), Known(int)>, lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r4_v21 = lit.load_consume (s1_v12) [] [mojito_var_use: mojito.var_use <Forward, Absent>]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Pair" []>)> !13;
        hlcf.return r4_v21
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block27v1():
        s0_v22 = lit.var_decl () [] [mojito_var: mojito.var <"pair", false>]: <() -> (lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !14;
        r0_v23 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !15;
        r1_v24 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(40))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !16;
        r2_v25 = kgen.struct_create (r0_v23, r1_v24) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Pair" []>)> !17;
        r3_v26 = mojito.value_copy (r2_v25) [] [mojito_constructor: kgen.func_symbol <"Pair.__copyinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Pair" []>) -> (lit.struct <"Pair" []>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"other", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.struct <"Pair" []>) -> (lit.struct <"Pair" []>)> !18;
        r4_v27 = mojito.field_get (r3_v26) [] [field: builtin.string "a"]: <(lit.struct <"Pair" []>) -> (kgen.simd <Known(1), Known(int)>)> !19;
        r5_v28 = mojito.value_copy (r3_v26) [] [mojito_constructor: kgen.func_symbol <"Pair.__copyinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Pair" []>) -> (lit.struct <"Pair" []>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"other", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.struct <"Pair" []>) -> (lit.struct <"Pair" []>)> !20;
        lit.ref_store (r5_v28, s0_v22) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Pair" []>), false>]: <(lit.struct <"Pair" []>, lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r6_v29 = mojito.ref_make (s0_v22) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(lit.struct <"Pair" []>), Absent>]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !21;
        r7_v30 = mojito.field_get (r6_v29) [] [field: builtin.string "b"]: <(lit.ref <lit.struct <"Pair" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !22;
        r8_v31 = kgen.struct_create (r0_v23, r1_v24) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>)> !23;
        r9_v32 = kgen.call (r8_v31) [] [callee: kgen.func_symbol <"second", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"t", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>) -> (kgen.simd <Known(1), Known(int)>)> !24;
        r10_v33 = kgen.param_constant () [] [value: interp.uninitmem <kgen.simd <Known(1), Known(int)>>]: <() -> (kgen.simd <Known(1), Known(int)>)> !25;
        r11_v34 = pop.array_create (r10_v33, r0_v23, r0_v23) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (pop.array <Known(3), kgen.simd <Known(1), Known(int)>>)> !26;
        r12_v35 = kgen.call (r11_v34) [] [callee: kgen.func_symbol <"dup", [] : kgen.generator <[], kgen.func <builtin.function <(pop.array <Known(3), kgen.simd <Known(1), Known(int)>>) -> (pop.array <Known(3), kgen.simd <Known(1), Known(int)>>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(pop.array <Known(3), kgen.simd <Known(1), Known(int)>>) -> (pop.array <Known(3), kgen.simd <Known(1), Known(int)>>)> !27;
        r13_v36 = pop.array_replace (r1_v24, r12_v35) [] [index: kgen.param_expr <mojito.index  | Constant(Int(1))>]: <(kgen.simd <Known(1), Known(int)>, pop.array <Known(3), kgen.simd <Known(1), Known(int)>>) -> (pop.array <Known(3), kgen.simd <Known(1), Known(int)>>)> !28;
        r14_v37 = pop.array_get (r13_v36) [] [index: kgen.param_expr <mojito.index  | Constant(Int(1))>]: <(pop.array <Known(3), kgen.simd <Known(1), Known(int)>>) -> (kgen.simd <Known(1), Known(int)>)> !29;
        r15_v38 = pop.array_get (r13_v36) [] [index: kgen.param_expr <mojito.index  | Constant(Int(2))>]: <(pop.array <Known(3), kgen.simd <Known(1), Known(int)>>) -> (kgen.simd <Known(1), Known(int)>)> !30;
        r16_v39 = pop.array_repeat (r1_v24) [] []: <(kgen.simd <Known(1), Known(int)>) -> (pop.array <Known(2), kgen.simd <Known(1), Known(int)>>)> !31;
        r17_v40 = pop.array_get (r16_v39) [] [index: kgen.param_expr <mojito.index  | Constant(Int(1))>]: <(pop.array <Known(2), kgen.simd <Known(1), Known(int)>>) -> (kgen.simd <Known(1), Known(int)>)> !32;
        r18_v41 = kgen.variant_create (r2_v25) [] [index: builtin.integer <1: i64>, mojito_constructor: kgen.func_symbol <"Pair.__moveinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Pair" []>) -> (lit.struct <"Pair" []>)>, <[DeinitMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"take", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.struct <"Pair" []>) -> (kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>)> !33;
        r19_v42 = kgen.variant_is (r18_v41) [] [index: builtin.integer <1: i64>]: <(kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>) -> (lit.struct <"Bool" []>)> !34;
        r20_v43 = mojito.variant_tag (r18_v41) [] []: <(kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !35;
        r21_v44 = kgen.variant_get (r18_v41) [] [index: builtin.integer <1: i64>]: <(kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>) -> (lit.struct <"Pair" []>)> !36;
        r22_v45 = mojito.field_get (r21_v44) [] [field: builtin.string "b"]: <(lit.struct <"Pair" []>) -> (kgen.simd <Known(1), Known(int)>)> !37;
        r23_v46 = mojito.value_copy (r18_v41) [] []: <(kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>) -> (kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>)> !38;
        r24_v47 = mojito.variant_take (r23_v46) [] [index: builtin.integer <1: i64>]: <(kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>) -> (lit.struct <"Pair" []>)> !39;
        r25_v48 = mojito.field_get (r24_v47) [] [field: builtin.string "a"]: <(lit.struct <"Pair" []>) -> (kgen.simd <Known(1), Known(int)>)> !40;
        r26_v49 = kgen.variant_create (r2_v25) [] [index: builtin.integer <1: i64>, mojito_constructor: kgen.func_symbol <"Pair.__moveinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Pair" []>) -> (lit.struct <"Pair" []>)>, <[DeinitMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"take", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.struct <"Pair" []>) -> (kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>)> !41;
        r27_v50 = kgen.variant_get (r26_v49) [] [index: builtin.integer <1: i64>]: <(kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>) -> (lit.struct <"Pair" []>)> !42;
        r28_v51 = mojito.field_get (r27_v50) [] [field: builtin.string "a"]: <(lit.struct <"Pair" []>) -> (kgen.simd <Known(1), Known(int)>)> !43;
        r29_v52 = kgen.variant_create (r1_v24) [] [index: builtin.integer <0: i64>]: <(kgen.simd <Known(1), Known(int)>) -> (kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>)> !44;
        r30_v53 = kgen.variant_is (r29_v52) [] [index: builtin.integer <1: i64>]: <(kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>) -> (lit.struct <"Bool" []>)> !45;
        r31_v54 = kgen.variant_get (r29_v52) [] [index: builtin.integer <0: i64>]: <(kgen.variant <kgen.simd <Known(1), Known(int)>, lit.struct <"Pair" []>>) -> (kgen.simd <Known(1), Known(int)>)> !46;
        r32_v55 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !47;
        r33_v56 = mojito.field_get (r19_v42) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(bool)>)> !48;
        r34_v57 = mojito.field_get (r30_v53) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(bool)>)> !49;
        r35_v58 = pop.select (r33_v56, r1_v24, r32_v55) [] []: <(kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !50;
        r36_v59 = pop.select (r34_v57, r1_v24, r32_v55) [] []: <(kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !51;
        r37_v60 = pop.add (r4_v27, r7_v30) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !52;
        r38_v61 = pop.add (r37_v60, r9_v32) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !53;
        r39_v62 = pop.add (r38_v61, r14_v37) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !54;
        r40_v63 = pop.add (r39_v62, r15_v38) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !55;
        r41_v64 = pop.add (r40_v63, r17_v40) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !56;
        r42_v65 = pop.add (r41_v64, r22_v45) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !57;
        r43_v66 = pop.add (r42_v65, r25_v48) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !58;
        r44_v67 = pop.add (r43_v66, r28_v51) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !59;
        r45_v68 = pop.add (r44_v67, r35_v58) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !60;
        r46_v69 = pop.add (r45_v68, r36_v59) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !61;
        r47_v70 = pop.add (r46_v69, r31_v54) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !62;
        r48_v71 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(310))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !63;
        r49_v72 = pop.sub (r47_v70, r48_v71) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !64;
        r50_v73 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !65;
        r51_v74 = pop.floordiv (r50_v73, r49_v72) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !66;
        hlcf.return r51_v74
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier second, mojito_symbol: builtin.string "second", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"t", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_slots: mojito.slots <[<"t", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block28v1(s0_v75: lit.ref <kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !67:
        r0_v76 = lit.ref_load (s0_v75) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>)> !68;
        r1_v77 = kgen.struct_extract (r0_v76) [] [index: kgen.param_expr <mojito.index  | Constant(Int(1))>]: <(kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>) -> (kgen.simd <Known(1), Known(int)>)> !69;
        hlcf.return r1_v77
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier dup, mojito_symbol: builtin.string "dup", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(pop.array <Known(3), kgen.simd <Known(1), Known(int)>>) -> (pop.array <Known(3), kgen.simd <Known(1), Known(int)>>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <(lit.ref <pop.array <Known(3), kgen.simd <Known(1), Known(int)>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (pop.array <Known(3), kgen.simd <Known(1), Known(int)>>)>, mojito_slots: mojito.slots <[<"a", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block29v1(s0_v78: lit.ref <pop.array <Known(3), kgen.simd <Known(1), Known(int)>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !70:
        r0_v79 = lit.ref_load (s0_v78) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <pop.array <Known(3), kgen.simd <Known(1), Known(int)>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (pop.array <Known(3), kgen.simd <Known(1), Known(int)>>)> !71;
        r1_v80 = mojito.value_copy (r0_v79) [] []: <(pop.array <Known(3), kgen.simd <Known(1), Known(int)>>) -> (pop.array <Known(3), kgen.simd <Known(1), Known(int)>>)> !72;
        hlcf.return r1_v80
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!7 = [builtin_given_names = builtin.given_names [s0]]
!8 = [builtin_given_names = builtin.given_names [s1]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!14 = [builtin_given_names = builtin.given_names [s0]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!20 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!23 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!24 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!25 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r10]]
!26 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!27 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!28 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!29 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!30 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!31 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!32 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!33 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!34 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r19]]
!35 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r20]]
!36 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r21]]
!37 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r22]]
!38 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r23]]
!39 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r24]]
!40 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r25]]
!41 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r26]]
!42 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r27]]
!43 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r28]]
!44 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r29]]
!45 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r30]]
!46 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r31]]
!47 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r32]]
!48 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r33]]
!49 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r34]]
!50 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r35]]
!51 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r36]]
!52 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r37]]
!53 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r38]]
!54 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r39]]
!55 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r40]]
!56 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r41]]
!57 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r42]]
!58 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r43]]
!59 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r44]]
!60 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r45]]
!61 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r46]]
!62 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r47]]
!63 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r48]]
!64 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r49]]
!65 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r50]]
!66 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r51]]
!67 = [builtin_given_names = builtin.given_names [s0]]
!68 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!69 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!70 = [builtin_given_names = builtin.given_names [s0]]
!71 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!72 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
