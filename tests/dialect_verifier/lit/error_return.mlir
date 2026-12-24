builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"error_return", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Reg___init__, mojito_symbol: builtin.string "Reg.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Reg" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier raises_reg, mojito_symbol: builtin.string "raises_reg", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <Default, [], Plain, []>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Var(0), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1():
        s0_v0 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !0;
        r0_v1 = kgen.call () [] [callee: kgen.func_symbol <"Reg.__init__", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Reg" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Reg" []>)> !1;
        lit.ref_store (r0_v1, s0_v0) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Reg" []>), false>]: <(lit.struct <"Reg" []>, lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        lit.error_return () [] []: <() -> ()>
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <359, 364, Absent>>["error_return.mojo": line: 13, column: 14], fused<mojito.span <359, 364, Absent>>["error_return.mojo": line: 13, column: 14]]], [builtin_given_names = builtin.given_names [r0]]
