builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier L, mojito_symbol: builtin.string "L", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Deinitable", "Movable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "close it", mojito_struct_decl: mojito.struct_decl <"thrown", [[Bool(false)], [Bool(true)]], [], [<"close", false>], true, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "own", type: builtin.type lit.struct <"Own" []>]: <() -> ()>;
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
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[]>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier L_close, mojito_symbol: builtin.string "L.close", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(s0_v0: lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier boom, mojito_symbol: builtin.string "boom", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Error" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Var(0), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1():
        s0_v1 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier thrown, mojito_symbol: builtin.string "thrown", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"L" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Error" []>) -> (kgen.none )>, <[OwnedInMem, ByrefError], <true, false>, <1, Default>>, <[<"l", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"l", false>]>, mojito_body: mojito.body <Var(1), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block12v1(s0_v2: lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !2:
        s1_v3 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !3;
        s2_v4 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r0", false>]: <() -> (lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !4;
        r1_v5, r0_v6 = kgen.call (s1_v3) [] [callee: kgen.func_symbol <"boom", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Error" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !5;
        hlcf.if (r1_v5) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block13v1():
            lit.ownership_mark_initialized (s1_v3) [] [mojito_place: mojito.place <Some(lit.struct <"Error" []>), Some(lit.struct <"Error" []>), Absent>]: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !6;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block14v1():
            hlcf.yield () [] []: <() -> ()>
        } !7;
        lit.ref_store (r0_v6, s2_v4) [] [mojito_var_store: mojito.var_store <Some(kgen.none ), false>]: <(kgen.none , lit.ref <kgen.none , lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !8;
        r2_v7 = mojito.ref_make (s0_v2) [] [mojito_place: mojito.place <Some(lit.struct <"L" []>), Some(lit.struct <"L" []>), Absent>]: <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !9;
        r3_v8 = kgen.call (r2_v7) [] [callee: kgen.func_symbol <"L.close", []> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !10;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s0]]
!2 = [builtin_given_names = builtin.given_names [s0]]
!3 = [builtin_given_names = builtin.given_names [s1]]
!4 = [builtin_given_names = builtin.given_names [s2]]
!5 = @[fused[fused<mojito.span <1354, 1360, Absent>>["thrown.mojo": line: 57, column: 9], fused<mojito.span <1354, 1360, Absent>>["thrown.mojo": line: 57, column: 9], fused<mojito.span <1354, 1360, Absent>>["thrown.mojo": line: 57, column: 9]]], [builtin_given_names = builtin.given_names [r1, r0]]
!6 = @[fused[fused<mojito.span <1354, 1360, Absent>>["thrown.mojo": line: 57, column: 9]]], []
!7 = @[fused[fused<mojito.span <1354, 1360, Absent>>["thrown.mojo": line: 57, column: 9]]], []
!8 = @[fused[fused<mojito.span <1354, 1360, Absent>>["thrown.mojo": line: 57, column: 9]]], []
!9 = @[fused[fused<mojito.span <1361, 1366, Absent>>["thrown.mojo": line: 58, column: 1], fused<mojito.span <1361, 1366, Some(0)>>["thrown.mojo": line: 58, column: 1]]], [builtin_given_names = builtin.given_names [r2]]
!10 = @[fused[fused<mojito.span <1361, 1375, Absent>>["thrown.mojo": line: 58, column: 13], fused<mojito.span <1361, 1375, Absent>>["thrown.mojo": line: 58, column: 13]]], [builtin_given_names = builtin.given_names [r3]]
