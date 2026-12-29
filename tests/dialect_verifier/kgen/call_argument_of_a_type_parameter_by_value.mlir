builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier by_type, mojito_symbol: builtin.string "by_type", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"by_type", 0, "T"> ["AnyType"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"by_type", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <Binder<<"by_type", 0, "T"> ["AnyType"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"x", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier calls_by_type, mojito_symbol: builtin.string "calls_by_type", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"x", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(s0_v35: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !42:
        r0_v36 = lit.ref_load (s0_v35) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !43;
        r1_v37 = kgen.call (r0_v36) [] [callee: kgen.func_symbol <"by_type", [Ty(lit.struct <"Reg" []>)] : kgen.generator <[lit.trait <"AnyType">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"by_type", 0, "T"> ["AnyType"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"by_type", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Reg" []>) -> (kgen.none )> !44;
        hlcf.return 
    }
}

outlined_attributes:
!42 = [builtin_given_names = builtin.given_names [s0]]
!43 = @[fused[fused<mojito.span <1644, 1645, Absent>>["call.mojo": line: 93, column: 13], fused<mojito.span <1644, 1645, Some(0)>>["call.mojo": line: 93, column: 13]]], [builtin_given_names = builtin.given_names [r0]]
!44 = @[fused[fused<mojito.span <1636, 1646, Absent>>["call.mojo": line: 93, column: 12], fused<mojito.span <1636, 1646, Absent>>["call.mojo": line: 93, column: 12]]], [builtin_given_names = builtin.given_names [r1]]
