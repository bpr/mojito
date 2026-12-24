builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: kgen.simd <Known(4), Known(int32)>):
        r1_v1 = pop.call_llvm_intrinsic (r0_v0) [] [intrin: kgen.param_expr <kgen.string  | Constant(KgenString("llvm.ctpop"))>, hasSideEffects: builtin.integer <0: i1>]: <(kgen.simd <Known(4), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)>;
        pop.call_llvm_intrinsic () [] [intrin: kgen.param_expr <kgen.string  | Constant(KgenString("llvm.trap"))>, hasSideEffects: builtin.integer <1: i1>]: <() -> ()>;
        hlcf.return r1_v1
    }
}
