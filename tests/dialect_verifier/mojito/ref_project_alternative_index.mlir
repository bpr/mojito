builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"ref_project", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier payload, mojito_symbol: builtin.string "payload", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.variant <lit.struct <"Reg" []>, lit.struct <"Other" []>>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"alt", PosOrKw, NotVararg, Absent>, <"reg", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.variant <lit.struct <"Reg" []>, lit.struct <"Other" []>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"alt", false>, <"reg", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(s0_v0: lit.ref <kgen.variant <lit.struct <"Reg" []>, lit.struct <"Other" []>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v2 = lit.ref_load (s1_v1) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !1;
        v3 = mojito.ref_project (s0_v0) [] [index: builtin.integer <2: i64>, mojito_project: mojito.project <Variant>]: <(lit.ref <kgen.variant <lit.struct <"Reg" []>, lit.struct <"Other" []>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        v91l_v4 = lit.ref_load (v3) [] [mojito_place: mojito.place <Some(kgen.variant <lit.struct <"Reg" []>, lit.struct <"Other" []>>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !2;
        hlcf.return r0_v2
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1]]
!1 = @[fused[fused<mojito.span <774, 777, Absent>>["ref_project.mojo": line: 29, column: 12], fused<mojito.span <774, 777, Some(1)>>["ref_project.mojo": line: 29, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!2 = [builtin_given_names = builtin.given_names [v91l]]
