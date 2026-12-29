builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mem, mojito_symbol: builtin.string "Mem", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"call_deinit_receiver", [[Bool(true)]], [], [<"finish", false>], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Mem_finish, mojito_symbol: builtin.string "Mem.finish", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier make, mojito_symbol: builtin.string "make", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Mem" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier ends, mojito_symbol: builtin.string "ends", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1():
        s0_v0 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r0", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !0;
        r0_v1 = kgen.call () [] [callee: kgen.func_symbol <"make", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Mem" []>)> !1;
        lit.ref_store (r0_v1, s0_v0) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), true>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !2;
        r1_v2 = mojito.ref_make (s0_v0) [] [mojito_place: mojito.place <Some(lit.struct <"Mem" []>), Some(lit.struct <"Mem" []>), Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !3;
        r2_v3 = kgen.call (r1_v2) [] [callee: kgen.func_symbol <"Mem.finish", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !4;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <331, 337, Absent>>["call_deinit_receiver.mojo": line: 19, column: 9], fused<mojito.span <331, 337, Absent>>["call_deinit_receiver.mojo": line: 19, column: 9]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <331, 346, Absent>>["call_deinit_receiver.mojo": line: 19, column: 18]]], []
!3 = @[fused[fused<mojito.span <331, 337, Absent>>["call_deinit_receiver.mojo": line: 19, column: 9], fused<mojito.span <331, 337, Some(0)>>["call_deinit_receiver.mojo": line: 19, column: 9]]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[fused<mojito.span <331, 346, Absent>>["call_deinit_receiver.mojo": line: 19, column: 18], fused<mojito.span <331, 346, Absent>>["call_deinit_receiver.mojo": line: 19, column: 18]]], [builtin_given_names = builtin.given_names [r2]]
