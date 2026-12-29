builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"ref_struct_ger", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Other, mojito_symbol: builtin.string "Other", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"ref_struct_ger", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier elements, mojito_symbol: builtin.string "elements", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain>>, <[<"tuple", PosOrKw, NotVararg, Absent>, <"array", PosOrKw, NotVararg, Absent>, <"reg", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"tuple", false>, <"array", false>, <"reg", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(s0_v0: lit.ref <kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s2_v2: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v3 = lit.ref_load (s2_v2) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !1;
        v4 = lit.ref_struct_ger (s0_v0) [] [index: builtin.integer <1: i64>]: <(lit.ref <kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Other" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        v90l_v5 = lit.ref_load (v4) [] [mojito_place: mojito.place <Some(kgen.struct <(lit.struct <"Reg" []>, lit.struct <"Other" []>)>), Some(lit.struct <"Other" []>), Absent>]: <(lit.ref <lit.struct <"Other" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Other" []>)> !2;
        v6 = lit.ref_struct_ger (s1_v1) [] [index: builtin.integer <1: i64>]: <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        v91l_v7 = lit.ref_load (v6) [] [mojito_place: mojito.place <Some(lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !3;
        hlcf.return r0_v3
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1, s2]]
!1 = @[fused[fused<mojito.span <1045, 1048, Absent>>["ref_struct_ger.mojo": line: 43, column: 12], fused<mojito.span <1045, 1048, Some(2)>>["ref_struct_ger.mojo": line: 43, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!2 = [builtin_given_names = builtin.given_names [v90l]]
!3 = [builtin_given_names = builtin.given_names [v91l]]
