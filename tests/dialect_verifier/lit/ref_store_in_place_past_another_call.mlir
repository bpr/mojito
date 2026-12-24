builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"access", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mem, mojito_symbol: builtin.string "Mem", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"access", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        lit.struct_field () [] [name: builtin.string "reg", type: builtin.type lit.struct <"Reg" []>]: <() -> ()>
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier make, mojito_symbol: builtin.string "make", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Mem" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier in_place, mojito_symbol: builtin.string "in_place", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Mem" []>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1():
        s0_v0 = lit.var_decl () [] [mojito_var: mojito.var <"mem", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !0;
        r0_v1 = kgen.call () [] [callee: kgen.func_symbol <"make", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Mem" []>)> !1;
        v99 = kgen.call () [] [callee: kgen.func_symbol <"make", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Mem" []>)>;
        lit.ref_store (r0_v1, s0_v0) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), true>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !2;
        r1_v2 = lit.load_consume (s0_v0) [] [mojito_var_use: mojito.var_use <Move, Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)> !3;
        hlcf.return r1_v2
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <1416, 1422, Absent>>["access.mojo": line: 73, column: 19], fused<mojito.span <1416, 1422, Absent>>["access.mojo": line: 73, column: 19]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <1416, 1422, Absent>>["access.mojo": line: 73, column: 19]]], []
!3 = @[fused[fused<mojito.span <1434, 1438, Absent>>["access.mojo": line: 74, column: 12], fused<mojito.span <1434, 1438, Some(0)>>["access.mojo": line: 74, column: 12]]], [builtin_given_names = builtin.given_names [r1]]
