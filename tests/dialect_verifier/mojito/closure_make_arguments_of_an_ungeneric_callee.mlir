builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"closure_make", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier closes, mojito_symbol: builtin.string "closes", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1():
        s0_v0 = lit.var_decl () [] [mojito_var: mojito.var <"f", false>]: <() -> (lit.ref <kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Thin, [Plain, Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !0;
        r0_v1 = mojito.closure_make () [] [callee: kgen.func_symbol <"closes$nested", [Ty(lit.struct <"Reg" []>)] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <() -> (kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Thin, [Plain, Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>)> !1;
        lit.ref_store (r0_v1, s0_v0) [] [mojito_var_store: mojito.var_store <Some(kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Thin, [Plain, Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>), false>]: <(kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Thin, [Plain, Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, lit.ref <kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Thin, [Plain, Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !2;
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier closes_nested, mojito_symbol: builtin.string "closes$nested", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Reg" []>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"x", false>, <"y", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Some("closes"), kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <469, 475, Absent>>["closure_make.mojo": line: 17, column: 13], fused<mojito.span <469, 475, Absent>>["closure_make.mojo": line: 17, column: 13]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <469, 475, Absent>>["closure_make.mojo": line: 17, column: 13]]], []
