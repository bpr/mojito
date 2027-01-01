builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Boom, mojito_symbol: builtin.string "Boom", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"again", [[Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block3v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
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
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier H, mojito_symbol: builtin.string "H", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"again", [[Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block10v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block11v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block12v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block13v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block14v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block15v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block16v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block17v1():
            
        }
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier H___init__, mojito_symbol: builtin.string "H.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"H" []>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"H" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier H___enter__, mojito_symbol: builtin.string "H.__enter__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier H___exit___ov_, mojito_symbol: builtin.string "H.__exit__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier H___exit___ov_Boom, mojito_symbol: builtin.string "H.__exit__$ov$Boom", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"Boom" []>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"err", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"Boom" []>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, mojito_slots: mojito.slots <[<"self", false>, <"err", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier might, mojito_symbol: builtin.string "might", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Boom" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Boom" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier go, mojito_symbol: builtin.string "go", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, lit.struct <"Boom" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"c", false>]>, mojito_body: mojito.body <Var(5), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block18v1(s0_v0: lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"$with1_mgr", false>]: <() -> (lit.ref <lit.struct <"H" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        s2_v2 = lit.var_decl () [] [mojito_var: mojito.var <"$with1_exc", false>]: <() -> (lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !2;
        s3_v3 = lit.var_decl () [] [mojito_var: mojito.var <"$with1_exc_value", false>]: <() -> (lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !3;
        s4_v4 = lit.var_decl () [] [mojito_var: mojito.var <"$with1_err", false>]: <() -> (lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !4;
        s5_v5 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !5;
        s6_v6 = lit.var_decl () [] [mojito_var: mojito.var <"$try_error0", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !6;
        s7_v7 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r6", false>]: <() -> (lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !7;
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block19v1():
            r0_v8 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !8;
            hlcf.if (r0_v8) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block20v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block21v1():
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            } !9;
            r1_v9 = kgen.call () [] [callee: kgen.func_symbol <"H.__init__", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"H" []>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"H" []>)> !10;
            lit.ref_store (r1_v9, s1_v1) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"H" []>), true>]: <(lit.struct <"H" []>, lit.ref <lit.struct <"H" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !11;
            r2_v10 = mojito.ref_make (s1_v1) [] [mojito_place: mojito.place <Some(lit.struct <"H" []>), Some(lit.struct <"H" []>), Absent>]: <(lit.ref <lit.struct <"H" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"H" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !12;
            r3_v11 = kgen.call (r2_v10) [] [callee: kgen.func_symbol <"H.__enter__", []> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"H" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )> !13;
            r4_v12 = kgen.param_constant () [] [value: kgen.simd <false : lit.struct <"Bool" []>>]: <() -> (lit.struct <"Bool" []>)> !14;
            lit.ref_store (r4_v12, s2_v2) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Bool" []>), false>]: <(lit.struct <"Bool" []>, lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !15;
            mojito.var_declare (s3_v3) [] []: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !16;
            lit.ownership_mark_initialized (s3_v3) [] [mojito_place: mojito.place <Some(lit.struct <"Boom" []>), Some(lit.struct <"Boom" []>), Absent>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !17;
            r5_v13 = kgen.param_constant () [] [value: kgen.none ]: <() -> (kgen.none )> !18;
            mojito.var_declare (s6_v6) [] []: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !19;
            lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Var(6)]>]: <() -> ()>
            {
              ^block22v1():
                mojito.var_declare (s4_v4) [] []: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !20;
                lit.try () [] [label: builtin.string "try<1>", mojito_try_error_slots: mojito.try_error_slots <[Var(4)]>]: <() -> ()>
                {
                  ^block23v1():
                    r7_v14, r6_v15 = kgen.call (s4_v4) [] [callee: kgen.func_symbol <"might", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Boom" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !21;
                    hlcf.if (r7_v14) [] []: <(lit.struct <"Bool" []>) -> ()>
                    {
                      ^block24v1():
                        lit.ownership_mark_initialized (s4_v4) [] [mojito_place: mojito.place <Some(lit.struct <"Boom" []>), Some(lit.struct <"Boom" []>), Absent>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !22;
                        lit.try_raise () [] [label: builtin.string "try<1>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
                    }
                    
                    {
                      ^block25v1():
                        hlcf.yield () [] []: <() -> ()>
                    } !23;
                    lit.ref_store (r6_v15, s7_v7) [] [mojito_var_store: mojito.var_store <Some(kgen.none ), false>]: <(kgen.none , lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !24;
                    lit.try_yield () [] []: <() -> ()>
                }
                
                {
                  ^block26v1():
                    lit.try_yield () [] []: <() -> ()>
                }
                
                {
                  ^block27v1():
                    hlcf.unreachable () [] []: <() -> ()>
                }
                
                {
                  ^block28v1():
                    r8_v16 = kgen.param_constant () [] [value: kgen.simd <true : lit.struct <"Bool" []>>]: <() -> (lit.struct <"Bool" []>)> !25;
                    r9_v17 = mojito.interiors_invalidate (s2_v2) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !26;
                    lit.ref_store (r8_v16, s2_v2) [] [mojito_var_store: mojito.var_store <Absent, false>]: <(lit.struct <"Bool" []>, lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !27;
                    lit.ownership_mark_destroyed (s3_v3) [] [mojito_place: mojito.place <Some(lit.struct <"Boom" []>), Some(lit.struct <"Boom" []>), Absent>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !28;
                    r10_v18 = kgen.param_constant () [] [value: kgen.none ]: <() -> (kgen.none )> !29;
                    r11_v19 = lit.load_consume (s4_v4) [] [mojito_var_use: mojito.var_use <Move, Absent>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Boom" []>)> !30;
                    r12_v20 = mojito.interiors_invalidate (s3_v3) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !31;
                    lit.ref_store (r11_v19, s3_v3) [] [mojito_var_store: mojito.var_store <Absent, false>]: <(lit.struct <"Boom" []>, lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !32;
                    lit.try_yield () [] []: <() -> ()>
                } !33;
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block29v1():
                r13_v21 = lit.ref_load (s2_v2) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !34;
                hlcf.if (r13_v21) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block30v1():
                    r14_v22 = mojito.ref_make (s1_v1) [] [mojito_place: mojito.place <Some(lit.struct <"H" []>), Some(lit.struct <"H" []>), Absent>]: <(lit.ref <lit.struct <"H" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"H" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !35;
                    r15_v23 = mojito.ref_make (s3_v3) [] [mojito_place: mojito.place <Some(lit.struct <"Boom" []>), Some(lit.struct <"Boom" []>), Absent>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !36;
                    r16_v24 = kgen.call (r14_v22, r15_v23) [] [callee: kgen.func_symbol <"H.__exit__$ov$Boom", []> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"Boom" []>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"err", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"H" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)> !37;
                    hlcf.if (r16_v24) [] []: <(lit.struct <"Bool" []>) -> ()>
                    {
                      ^block31v1():
                        hlcf.yield () [] []: <() -> ()>
                    }
                    
                    {
                      ^block32v1():
                        r17_v25 = lit.load_consume (s3_v3) [] [mojito_var_use: mojito.var_use <Move, Absent>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Boom" []>)> !38;
                        lit.ref_store (r17_v25, s5_v5) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Boom" []>), false>]: <(lit.struct <"Boom" []>, lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !39;
                        lit.error_return () [] []: <() -> ()>
                    } !40;
                    hlcf.yield () [] []: <() -> ()>
                }
                
                {
                  ^block33v1():
                    lit.ownership_mark_destroyed (s3_v3) [] [mojito_place: mojito.place <Some(lit.struct <"Boom" []>), Some(lit.struct <"Boom" []>), Absent>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !41;
                    r18_v26 = kgen.param_constant () [] [value: kgen.none ]: <() -> (kgen.none )> !42;
                    r19_v27 = mojito.ref_make (s1_v1) [] [mojito_place: mojito.place <Some(lit.struct <"H" []>), Some(lit.struct <"H" []>), Absent>]: <(lit.ref <lit.struct <"H" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"H" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !43;
                    r20_v28 = kgen.call (r19_v27) [] [callee: kgen.func_symbol <"H.__exit__$ov$", []> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"H" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )> !44;
                    hlcf.yield () [] []: <() -> ()>
                } !45;
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block34v1():
                hlcf.unreachable () [] []: <() -> ()> !46
            }
            
            {
              ^block35v1():
                hlcf.unreachable () [] []: <() -> ()>
            } !47;
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        } !48;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = [builtin_given_names = builtin.given_names [s2]]
!3 = [builtin_given_names = builtin.given_names [s3]]
!4 = [builtin_given_names = builtin.given_names [s4]]
!5 = [builtin_given_names = builtin.given_names [s5]]
!6 = [builtin_given_names = builtin.given_names [s6]]
!7 = [builtin_given_names = builtin.given_names [s7]]
!8 = @[fused[fused<mojito.span <573, 574, Absent>>["slot_marked_initialized_again.mojo": line: 28, column: 11], fused<mojito.span <573, 574, Some(0)>>["slot_marked_initialized_again.mojo": line: 28, column: 11]]], [builtin_given_names = builtin.given_names [r0]]
!9 = @[fused[fused<mojito.span <573, 574, Absent>>["slot_marked_initialized_again.mojo": line: 28, column: 11]]], []
!10 = @[fused[fused<mojito.span <589, 592, Absent>>["slot_marked_initialized_again.mojo": line: 29, column: 15], fused<mojito.span <589, 592, Absent>>["slot_marked_initialized_again.mojo": line: 29, column: 15]]], [builtin_given_names = builtin.given_names [r1]]
!11 = @[fused[fused<mojito.span <589, 592, Absent>>["slot_marked_initialized_again.mojo": line: 29, column: 15]]], []
!12 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Some(1)>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r2]]
!13 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r3]]
!14 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r4]]
!15 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!16 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!17 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!18 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r5]]
!19 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!20 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!21 = @[fused[fused<mojito.span <606, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <606, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <606, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r7, r6]]
!22 = @[fused[fused<mojito.span <606, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!23 = @[fused[fused<mojito.span <606, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!24 = @[fused[fused<mojito.span <606, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!25 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r8]]
!26 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Some(2)>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r9]]
!27 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!28 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!29 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r10]]
!30 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Some(4)>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r11]]
!31 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Some(3)>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r12]]
!32 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!33 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!34 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Some(2)>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r13]]
!35 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Some(1)>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r14]]
!36 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Some(3)>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r15]]
!37 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r16]]
!38 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Some(3)>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r17]]
!39 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!40 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!41 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!42 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r18]]
!43 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Some(1)>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r19]]
!44 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18], fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], [builtin_given_names = builtin.given_names [r20]]
!45 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!46 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!47 = @[fused[fused<mojito.span <584, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
!48 = @[fused[fused<mojito.span <567, 613, Absent>>["slot_marked_initialized_again.mojo": line: 30, column: 18]]], []
