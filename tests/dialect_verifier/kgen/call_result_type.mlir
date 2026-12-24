builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Other, mojito_symbol: builtin.string "Other", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier keyword, mojito_symbol: builtin.string "keyword", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"by", Kw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"x", false>, <"by", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier calls_keyword, mojito_symbol: builtin.string "calls_keyword", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Other" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"x", false>, <"y", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1(s0_v0: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <lit.struct <"Other" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v2 = lit.ref_load (s0_v0) [] [mojito_place: mojito.place <Some(lit.struct <"Reg" []>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !1;
        r1_v3 = lit.ref_load (s1_v1) [] [mojito_place: mojito.place <Some(lit.struct <"Other" []>), Some(lit.struct <"Other" []>), Absent>]: <(lit.ref <lit.struct <"Other" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Other" []>)> !2;
        r2_v4 = kgen.call (r0_v2, r1_v3) [] [callee: kgen.func_symbol <"keyword", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"by", Kw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Other" []>)> !3;
        hlcf.return r2_v4
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1]]
!1 = @[fused[fused<mojito.span <1373, 1374, Absent>>["call.mojo": line: 77, column: 20], fused<mojito.span <1373, 1374, Some(0)>>["call.mojo": line: 77, column: 20]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <1379, 1380, Absent>>["call.mojo": line: 77, column: 26], fused<mojito.span <1379, 1380, Some(1)>>["call.mojo": line: 77, column: 26]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[fused<mojito.span <1365, 1381, Absent>>["call.mojo": line: 77, column: 19], fused<mojito.span <1365, 1381, Absent>>["call.mojo": line: 77, column: 19]]], [builtin_given_names = builtin.given_names [r2]]
