builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Boom, mojito_symbol: builtin.string "Boom", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"arm", [[Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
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
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier R, mojito_symbol: builtin.string "R", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Deinitable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "close it", mojito_struct_decl: mojito.struct_decl <"arm", [[Bool(false)]], [], [<"close", false>], true, [], [], []>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[]>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block17v1():
            
        }
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier R___init__, mojito_symbol: builtin.string "R.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"R" []>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"R" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier R_close, mojito_symbol: builtin.string "R.close", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier might, mojito_symbol: builtin.string "might", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Boom" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Boom" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier other, mojito_symbol: builtin.string "other", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Boom" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Boom" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier go, mojito_symbol: builtin.string "go", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, lit.struct <"Boom" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"c", false>]>, mojito_body: mojito.body <Var(2), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block18v1(s0_v0: lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"r", false>]: <() -> (lit.ref <lit.struct <"R" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        s2_v2 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !2;
        s3_v3 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r2", false>]: <() -> (lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !3;
        s4_v4 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r4", false>]: <() -> (lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !4;
        r0_v5 = kgen.call () [] [callee: kgen.func_symbol <"R.__init__", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"R" []>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"R" []>)> !5;
        lit.ref_store (r0_v5, s1_v1) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"R" []>), true>]: <(lit.struct <"R" []>, lit.ref <lit.struct <"R" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !6;
        r1_v6 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !7;
        hlcf.if (r1_v6) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block19v1():
            r3_v9, r2_v10 = kgen.call (s2_v2) [] [callee: kgen.func_symbol <"might", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Boom" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !8;
            hlcf.if (r3_v9) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block20v1():
                lit.ownership_mark_initialized (s2_v2) [] [mojito_place: mojito.place <Some(lit.struct <"Boom" []>), Some(lit.struct <"Boom" []>), Absent>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !9;
                lit.error_return () [] []: <() -> ()>
            }
            
            {
              ^block21v1():
                hlcf.yield () [] []: <() -> ()>
            } !10;
            lit.ref_store (r2_v10, s3_v3) [] [mojito_var_store: mojito.var_store <Some(kgen.none ), false>]: <(kgen.none , lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !11;
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block22v1():
            r5_v11, r4_v12 = kgen.call (s2_v2) [] [callee: kgen.func_symbol <"other", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Boom" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !12;
            hlcf.if (r5_v11) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block23v1():
                lit.ownership_mark_initialized (s2_v2) [] [mojito_place: mojito.place <Some(lit.struct <"Boom" []>), Some(lit.struct <"Boom" []>), Absent>]: <(lit.ref <lit.struct <"Boom" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !13;
                lit.error_return () [] []: <() -> ()>
            }
            
            {
              ^block24v1():
                hlcf.yield () [] []: <() -> ()>
            } !14;
            lit.ref_store (r4_v12, s4_v4) [] [mojito_var_store: mojito.var_store <Some(kgen.none ), false>]: <(kgen.none , lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !15;
            hlcf.yield () [] []: <() -> ()>
        } !16;
        r6_v7 = mojito.ref_make (s1_v1) [] [mojito_place: mojito.place <Some(lit.struct <"R" []>), Some(lit.struct <"R" []>), Absent>]: <(lit.ref <lit.struct <"R" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"R" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !17;
        r7_v8 = kgen.call (r6_v7) [] [callee: kgen.func_symbol <"R.close", []> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"R" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !18;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = [builtin_given_names = builtin.given_names [s2]]
!3 = [builtin_given_names = builtin.given_names [s3]]
!4 = [builtin_given_names = builtin.given_names [s4]]
!5 = @[fused[fused<mojito.span <477, 480, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 26, column: 14], fused<mojito.span <477, 480, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 26, column: 14]]], [builtin_given_names = builtin.given_names [r0]]
!6 = @[fused[fused<mojito.span <477, 480, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 26, column: 14]]], []
!7 = @[fused[fused<mojito.span <488, 489, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 27, column: 8], fused<mojito.span <488, 489, Some(0)>>["abandoned_by_a_raise_in_an_arm.mojo": line: 27, column: 8]]], [builtin_given_names = builtin.given_names [r1]]
!8 = @[fused[fused<mojito.span <499, 506, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 28, column: 14], fused<mojito.span <499, 506, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 28, column: 14], fused<mojito.span <499, 506, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 28, column: 14]]], [builtin_given_names = builtin.given_names [r3, r2]]
!9 = @[fused[fused<mojito.span <499, 506, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 28, column: 14]]], []
!10 = @[fused[fused<mojito.span <499, 506, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 28, column: 14]]], []
!11 = @[fused[fused<mojito.span <499, 506, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 28, column: 14]]], []
!12 = @[fused[fused<mojito.span <525, 532, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 30, column: 14], fused<mojito.span <525, 532, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 30, column: 14], fused<mojito.span <525, 532, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 30, column: 14]]], [builtin_given_names = builtin.given_names [r5, r4]]
!13 = @[fused[fused<mojito.span <525, 532, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 30, column: 14]]], []
!14 = @[fused[fused<mojito.span <525, 532, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 30, column: 14]]], []
!15 = @[fused[fused<mojito.span <525, 532, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 30, column: 14]]], []
!16 = @[fused[fused<mojito.span <488, 489, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 27, column: 8]]], []
!17 = @[fused[fused<mojito.span <537, 538, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 31, column: 5], fused<mojito.span <537, 538, Some(1)>>["abandoned_by_a_raise_in_an_arm.mojo": line: 31, column: 5]]], [builtin_given_names = builtin.given_names [r6]]
!18 = @[fused[fused<mojito.span <537, 547, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 31, column: 13], fused<mojito.span <537, 547, Absent>>["abandoned_by_a_raise_in_an_arm.mojo": line: 31, column: 13]]], [builtin_given_names = builtin.given_names [r7]]
