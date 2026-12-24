builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(float32)>, kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(1), Known(float32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(float32)>, kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(1), Known(float32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: kgen.simd <Known(1), Known(float32)>, r1_v1: kgen.simd <Known(1), Known(float32)>):
        r2_v2 = pop.add (r0_v0, r1_v1) [] [fastmathFlags: kgen.param_expr <kgen.deferred  | Constant(MlirAttr("#pop.fmf<nnan>"))>]: <(kgen.simd <Known(1), Known(float32)>, kgen.simd <Known(1), Known(float32)>) -> (kgen.simd <Known(1), Known(float32)>)>;
        hlcf.return r2_v2
    }
}
