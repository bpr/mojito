builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call_indirect", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier indirect, mojito_symbol: builtin.string "indirect", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <0, Thin>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"f", PosOrKw, NotVararg, Absent>, <"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <0, Thin>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"f", false>, <"x", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(s0_v0: lit.ref <kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <0, Thin>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v2 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <0, Thin>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <0, Thin>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>)> !1;
        r1_v3 = lit.ref_load (s1_v1) [] [mojito_place: mojito.place <Some(lit.struct <"Reg" []>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !2;
        r2_v4 = kgen.call_indirect (r0_v2, r1_v3) [] [mojito_call_indirect: mojito.call_indirect <Some("__trait_dispatch.__call__$ov$Reg"), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <0, Thin>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)> !3;
        hlcf.return r2_v4
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1]]
!1 = @[fused[fused<mojito.span <480, 484, Absent>>["call_indirect.mojo": line: 22, column: 13], fused<mojito.span <480, 484, Some(0)>>["call_indirect.mojo": line: 22, column: 13]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <482, 483, Absent>>["call_indirect.mojo": line: 22, column: 14], fused<mojito.span <482, 483, Some(1)>>["call_indirect.mojo": line: 22, column: 14]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[fused<mojito.span <480, 484, Absent>>["call_indirect.mojo": line: 22, column: 13], fused<mojito.span <480, 484, Absent>>["call_indirect.mojo": line: 22, column: 13]]], [builtin_given_names = builtin.given_names [r2]]
