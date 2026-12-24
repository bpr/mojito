builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"if", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier look, mojito_symbol: builtin.string "look", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"x", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier chooses, mojito_symbol: builtin.string "chooses", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, lit.struct <"Reg" []>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"c", PosOrKw, NotVararg, Absent>, <"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"c", false>, <"x", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(s0_v0: lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v2 = lit.ref_load (s1_v1) [] [mojito_place: mojito.place <Some(lit.struct <"Reg" []>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !1;
        r1_v3 = kgen.call (r0_v2) [] [callee: kgen.func_symbol <"look", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Reg" []>) -> (kgen.none )> !2;
        r2_v4 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !3;
        hlcf.if (r2_v4) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block4v1():
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block5v1():
            hlcf.yield () [] []: <() -> ()>
        } !4;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1]]
!1 = @[fused[fused<mojito.span <248, 249, Absent>>["if.mojo": line: 15, column: 10], fused<mojito.span <248, 249, Some(1)>>["if.mojo": line: 15, column: 10]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <243, 250, Absent>>["if.mojo": line: 15, column: 9], fused<mojito.span <243, 250, Absent>>["if.mojo": line: 15, column: 9]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[fused<mojito.span <258, 259, Absent>>["if.mojo": line: 16, column: 8], fused<mojito.span <258, 259, Some(0)>>["if.mojo": line: 16, column: 8]]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[fused<mojito.span <258, 259, Absent>>["if.mojo": line: 16, column: 8]]], []
