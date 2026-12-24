builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier owns, mojito_symbol: builtin.string "owns", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[OwnedInMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"x", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier calls_owns, mojito_symbol: builtin.string "calls_owns", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"x", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block9v1(s0_v32: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !39:
        r0_v33 = lit.ref_load (s0_v32) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !40;
        r1_v34 = kgen.call (s0_v32) [] [callee: kgen.func_symbol <"owns", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[OwnedInMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !41;
        hlcf.return r1_v34
    }
}

outlined_attributes:
!39 = [builtin_given_names = builtin.given_names [s0]]
!40 = @[fused[fused<mojito.span <1600, 1601, Absent>>["call.mojo": line: 89, column: 17], fused<mojito.span <1600, 1601, Some(0)>>["call.mojo": line: 89, column: 17]]], [builtin_given_names = builtin.given_names [r0]]
!41 = @[fused[fused<mojito.span <1595, 1602, Absent>>["call.mojo": line: 89, column: 16], fused<mojito.span <1595, 1602, Absent>>["call.mojo": line: 89, column: 16]]], [builtin_given_names = builtin.given_names [r1]]
