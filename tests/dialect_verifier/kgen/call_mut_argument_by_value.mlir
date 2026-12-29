builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mem, mojito_symbol: builtin.string "Mem", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"call", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        lit.struct_field () [] [name: builtin.string "reg", type: builtin.type lit.struct <"Reg" []>]: <() -> ()>
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier by_address, mojito_symbol: builtin.string "by_address", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"Mem" []>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Imm, Mut], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"m", PosOrKw, NotVararg, Absent>, <"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"Mem" []>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"m", false>, <"n", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier calls_by_address, mojito_symbol: builtin.string "calls_by_address", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"Mem" []>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Mut], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"m", PosOrKw, NotVararg, Absent>, <"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"m", false>, <"n", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block13v1(s0_v44: lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v45: lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !51:
        r1_v46 = lit.ref_load (s1_v45) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)> !52;
        r0_v47 = mojito.ref_make (s0_v44) [] [mojito_place: mojito.place <Some(lit.struct <"Mem" []>), Some(lit.struct <"Mem" []>), Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !53;
        r3_v48 = mojito.interiors_invalidate (s1_v45) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !54;
        r2_v49 = kgen.call (r0_v47, r1_v46) [] [callee: kgen.func_symbol <"by_address", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.struct <"Mem" []>, Implicit<0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Imm, Mut], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"m", PosOrKw, NotVararg, Absent>, <"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, lit.struct <"Mem" []>) -> (kgen.none )> !55;
        hlcf.return 
    }
}

outlined_attributes:
!51 = [builtin_given_names = builtin.given_names [s0, s1]]
!52 = @[fused[fused<mojito.span <1840, 1841, Absent>>["call.mojo": line: 105, column: 19], fused<mojito.span <1840, 1841, Some(1)>>["call.mojo": line: 105, column: 19]]], [builtin_given_names = builtin.given_names [r1]]
!53 = @[fused[fused<mojito.span <1837, 1838, Absent>>["call.mojo": line: 105, column: 16], fused<mojito.span <1837, 1838, Some(0)>>["call.mojo": line: 105, column: 16]]], [builtin_given_names = builtin.given_names [r0]]
!54 = @[fused[fused<mojito.span <1840, 1841, Absent>>["call.mojo": line: 105, column: 19], fused<mojito.span <1840, 1841, Some(1)>>["call.mojo": line: 105, column: 19]]], [builtin_given_names = builtin.given_names [r3]]
!55 = @[fused[fused<mojito.span <1826, 1842, Absent>>["call.mojo": line: 105, column: 15], fused<mojito.span <1826, 1842, Absent>>["call.mojo": line: 105, column: 15]]], [builtin_given_names = builtin.given_names [r2]]
