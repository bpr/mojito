builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"ref_project", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier rebinds, mojito_symbol: builtin.string "rebinds", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"reg", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"reg", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(s0_v0: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v1 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !1;
        v2 = mojito.ref_project (s0_v0) [] [mojito_project: mojito.project <Rebind>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <mojito.runtime_pack <(lit.struct <"Other" []>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        v92l_v3 = lit.ref_load (v2) [] [mojito_place: mojito.place <Some(lit.struct <"Reg" []>), Some(mojito.runtime_pack <(lit.struct <"Other" []>)>), Absent>]: <(lit.ref <mojito.runtime_pack <(lit.struct <"Other" []>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (mojito.runtime_pack <(lit.struct <"Other" []>)>)> !2;
        hlcf.return r0_v1
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <821, 824, Absent>>["ref_project.mojo": line: 33, column: 12], fused<mojito.span <821, 824, Some(0)>>["ref_project.mojo": line: 33, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!2 = [builtin_given_names = builtin.given_names [v92l]]
