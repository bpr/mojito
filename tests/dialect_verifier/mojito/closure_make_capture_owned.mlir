builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"closure_make", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier captures, mojito_symbol: builtin.string "captures", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"x", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(s0_v0: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"f", false>]: <() -> (lit.ref <kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"z", PosOrKw, NotVararg, Absent>] {}>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = mojito.closure_make (s0_v0) [] [callee: kgen.func_symbol <"captures$nested", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[DeinitMem, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"y", PosOrKw, NotVararg, Absent>, <"z", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"z", PosOrKw, NotVararg, Absent>] {}>>)> !2;
        lit.ref_store (r0_v2, s1_v1) [] [mojito_var_store: mojito.var_store <Some(kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"z", PosOrKw, NotVararg, Absent>] {}>>), false>]: <(kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"z", PosOrKw, NotVararg, Absent>] {}>>, lit.ref <kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"z", PosOrKw, NotVararg, Absent>] {}>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !3;
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier captures_nested, mojito_symbol: builtin.string "captures$nested", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[DeinitMem, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"y", PosOrKw, NotVararg, Absent>, <"z", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Reg" []>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"y", false>, <"z", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Some("captures"), kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = @[fused[fused<mojito.span <671, 677, Absent>>["closure_make.mojo": line: 31, column: 13], fused<mojito.span <671, 677, Absent>>["closure_make.mojo": line: 31, column: 13]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <671, 677, Absent>>["closure_make.mojo": line: 31, column: 13]]], []
