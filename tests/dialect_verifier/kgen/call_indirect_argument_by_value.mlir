builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mem, mojito_symbol: builtin.string "Mem", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"call_indirect", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier by_address, mojito_symbol: builtin.string "by_address", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.func <builtin.function <(lit.struct <"Mem" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Thin, [Plain], Plain>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>>, lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"f", PosOrKw, NotVararg, Absent>, <"m", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.func <builtin.function <(lit.struct <"Mem" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Thin, [Plain], Plain>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"f", false>, <"m", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1(s0_v5: lit.ref <kgen.func <builtin.function <(lit.struct <"Mem" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Thin, [Plain], Plain>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v6: lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !4:
        r0_v7 = lit.ref_load (s0_v5) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <kgen.func <builtin.function <(lit.struct <"Mem" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Thin, [Plain], Plain>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.func <builtin.function <(lit.struct <"Mem" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Thin, [Plain], Plain>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>>)> !5;
        r1_v8 = lit.ref_load (s1_v6) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)> !6;
        r2_v9 = kgen.call_indirect (r0_v7, r1_v8) [] [mojito_call_indirect: mojito.call_indirect <Some("__trait_dispatch.__call__$ov$Mem"), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(kgen.func <builtin.function <(lit.struct <"Mem" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Thin, [Plain], Plain>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>>, lit.struct <"Mem" []>) -> (kgen.none )> !7;
        hlcf.return 
    }
}

outlined_attributes:
!4 = [builtin_given_names = builtin.given_names [s0, s1]]
!5 = @[fused[fused<mojito.span <541, 545, Absent>>["call_indirect.mojo": line: 26, column: 6], fused<mojito.span <541, 545, Some(0)>>["call_indirect.mojo": line: 26, column: 6]]], [builtin_given_names = builtin.given_names [r0]]
!6 = @[fused[fused<mojito.span <543, 544, Absent>>["call_indirect.mojo": line: 26, column: 7], fused<mojito.span <543, 544, Some(1)>>["call_indirect.mojo": line: 26, column: 7]]], [builtin_given_names = builtin.given_names [r1]]
!7 = @[fused[fused<mojito.span <541, 545, Absent>>["call_indirect.mojo": line: 26, column: 6], fused<mojito.span <541, 545, Absent>>["call_indirect.mojo": line: 26, column: 6]]], [builtin_given_names = builtin.given_names [r2]]
