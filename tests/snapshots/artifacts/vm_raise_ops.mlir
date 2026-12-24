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
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Code, mojito_symbol: builtin.string "Code", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"RegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"memory", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block18v1():
        lit.struct_field () [] [name: builtin.string "value", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "spare", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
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
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Stop, mojito_symbol: builtin.string "Stop", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"RegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"memory", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block26v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block27v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block28v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block29v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block30v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block31v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block32v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block33v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier fail, mojito_symbol: builtin.string "fail", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, lit.struct <"Code" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, ByrefError], <true, false>, <Default, [Plain], Plain, []>>, <[<"n", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_slots: mojito.slots <[<"n", false>]>, mojito_body: mojito.body <Var(1), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block34v1(s0_v0: lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Code" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        r1_v3 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !3;
        r3_v4 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !4;
        r2_v5 = pop.cmp (r0_v2, r1_v3) [] [pred: kgen.cmp_pred <Gt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !5;
        hlcf.if (r2_v5) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block35v1():
            r4_v6 = kgen.struct_create (r0_v2, r3_v4) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Code" []>)> !6;
            lit.ref_store (r4_v6, s1_v1) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Code" []>), false>]: <(lit.struct <"Code" []>, lit.ref <lit.struct <"Code" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block36v1():
            hlcf.yield () [] []: <() -> ()>
        };
        hlcf.return r0_v2
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier stop, mojito_symbol: builtin.string "stop", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Stop" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <Default, [], Plain, []>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Var(0), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block37v1():
        s0_v7 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Stop" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !7;
        r0_v8 = kgen.struct_create () [] []: <() -> (lit.struct <"Stop" []>)> !8;
        lit.ref_store (r0_v8, s0_v7) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Stop" []>), false>]: <(lit.struct <"Stop" []>, lit.ref <lit.struct <"Stop" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        lit.error_return () [] []: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Stop" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[ByrefError], <true, false>, <Default, [], Plain, []>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Var(1), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block38v1():
        s0_v9 = lit.var_decl () [] [mojito_var: mojito.var <"e", false>]: <() -> (lit.ref <lit.struct <"Code" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !9;
        s1_v10 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Stop" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !10;
        r0_v11 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !11;
        r1_v12 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(5))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !12;
        r9_v13 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(10))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !13;
        r11_v14 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(50))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !14;
        r13_v15 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !15;
        r17_v16 = kgen.param_constant () [] [value: interp.uninitmem <lit.struct <"Bool" []>>]: <() -> (lit.struct <"Bool" []>)> !16;
        mojito.var_declare (s0_v9) [] []: <(lit.ref <lit.struct <"Code" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r7_v17 = lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Var(0)]>]: <() -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block39v1():
            r3_v22, r2_v23 = kgen.call (r0_v11, s0_v9) [] [callee: kgen.func_symbol <"fail", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, lit.struct <"Code" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, ByrefError], <true, false>, <Default, [Plain], Plain, []>>, <[<"n", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>, lit.ref <lit.struct <"Code" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.simd <Known(1), Known(int)>)> !17;
            hlcf.if (r3_v22) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block40v1():
                lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
            }
            
            {
              ^block41v1():
                hlcf.yield () [] []: <() -> ()>
            };
            r5_v24, r4_v25 = kgen.call (r1_v12, s0_v9) [] [callee: kgen.func_symbol <"fail", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, lit.struct <"Code" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, ByrefError], <true, false>, <Default, [Plain], Plain, []>>, <[<"n", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>, lit.ref <lit.struct <"Code" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.simd <Known(1), Known(int)>)> !18;
            hlcf.if (r5_v24) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block42v1():
                lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
            }
            
            {
              ^block43v1():
                hlcf.yield () [] []: <() -> ()>
            };
            r6_v26 = pop.add (r2_v23, r4_v25) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !19;
            lit.try_yield (r6_v26) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block44v1(v27: kgen.simd <Known(1), Known(int)>):
            lit.try_yield (v27) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block45v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block46v1():
            v28 = lit.ref_struct_ger (s0_v9) [] [field: builtin.string "value"]: <(lit.ref <lit.struct <"Code" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
            r8_v29 = lit.ref_load (v28) [] [mojito_place: mojito.place <Some(lit.struct <"Code" []>), Some(kgen.simd <Known(1), Known(int)>), Absent>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !20;
            r10_v30 = pop.mul (r8_v29, r9_v13) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !21;
            lit.try_yield (r10_v30) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !22;
        r12_v18 = pop.sub (r7_v17, r11_v14) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !23;
        r14_v19 = pop.floordiv (r13_v15, r12_v18) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !24;
        r16_v20, r15_v21 = kgen.call (s1_v10) [] [callee: kgen.func_symbol <"stop", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Stop" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <Default, [], Plain, []>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Stop" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !25;
        hlcf.if (r16_v20) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block47v1():
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block48v1():
            hlcf.yield () [] []: <() -> ()>
        };
        hlcf.return r14_v19
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!7 = [builtin_given_names = builtin.given_names [s0]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!9 = [builtin_given_names = builtin.given_names [s0]]
!10 = [builtin_given_names = builtin.given_names [s1]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!17 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r3, r2]]
!18 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r5, r4]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!20 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r10]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!23 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!24 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!25 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r16, r15]]
