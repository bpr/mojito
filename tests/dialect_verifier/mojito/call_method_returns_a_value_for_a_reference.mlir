builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call_method", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mem, mojito_symbol: builtin.string "Mem", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"call_method", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        lit.struct_field () [] [name: builtin.string "reg", type: builtin.type lit.struct <"Reg" []>]: <() -> ()>
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Mem_reads, mojito_symbol: builtin.string "Mem.reads", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>, lit.ref <lit.struct <"Mem" []>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>)>, <[Unspelled, Unspelled, Unspelled], <false, true>, <Default, [Plain, Plain, Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>, <"reg", PosOrKw, NotVararg, Absent>, <"other", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>, lit.ref <lit.struct <"Mem" []>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>)>, mojito_slots: mojito.slots <[<"self", false>, <"reg", false>, <"other", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier member, mojito_symbol: builtin.string "member", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"m", PosOrKw, NotVararg, Absent>, <"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"m", false>, <"x", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1(s0_v10: lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v11: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !8:
        r0_v12 = mojito.ref_make (s0_v10) [] [mojito_place: mojito.place <Some(lit.struct <"Mem" []>), Some(lit.struct <"Mem" []>), Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !9;
        r1_v13 = lit.ref_load (s1_v11) [] [mojito_place: mojito.place <Some(lit.struct <"Reg" []>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !10;
        r2_v14 = mojito.ref_make (s0_v10) [] [mojito_place: mojito.place <Some(lit.struct <"Mem" []>), Some(lit.struct <"Mem" []>), Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !11;
        r3_v15 = mojito.call_method (r0_v12, r1_v13, r2_v14) [] [mojito_method_call: mojito.method_call <"reads", Some("Mem.reads"), false, Absent, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Reg" []>)> !12;
        hlcf.return r3_v15
    }
}

outlined_attributes:
!8 = [builtin_given_names = builtin.given_names [s0, s1]]
!9 = @[fused[fused<mojito.span <876, 877, Absent>>["call_method.mojo": line: 33, column: 12], fused<mojito.span <876, 877, Some(0)>>["call_method.mojo": line: 33, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!10 = @[fused[fused<mojito.span <884, 885, Absent>>["call_method.mojo": line: 33, column: 20], fused<mojito.span <884, 885, Some(1)>>["call_method.mojo": line: 33, column: 20]]], [builtin_given_names = builtin.given_names [r1]]
!11 = @[fused[fused<mojito.span <887, 888, Absent>>["call_method.mojo": line: 33, column: 23], fused<mojito.span <887, 888, Some(0)>>["call_method.mojo": line: 33, column: 23]]], [builtin_given_names = builtin.given_names [r2]]
!12 = @[fused[fused<mojito.span <876, 889, Absent>>["call_method.mojo": line: 33, column: 19], fused<mojito.span <876, 889, Absent>>["call_method.mojo": line: 33, column: 19]]], [builtin_given_names = builtin.given_names [r3]]
