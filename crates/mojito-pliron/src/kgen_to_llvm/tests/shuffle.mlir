builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int16)>) -> (kgen.simd <Known(4), Known(int16)>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int16)>) -> (kgen.simd <Known(4), Known(int16)>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: kgen.simd <Known(4), Known(int16)>):
        r1_v1 = pop.simd_shuffle (r0_v0, r0_v0) [] [mask: mojito.param <pop.array <Known(4), mojito.index > | Constant(PopArray<mojito.index  [mojito.param <mojito.index  | Constant(Index(3))>, mojito.param <mojito.index  | Constant(Index(6))>, mojito.param <mojito.index  | Constant(Index(1))>, mojito.param <mojito.index  | Constant(Index(0))>]>)>]: <(kgen.simd <Known(4), Known(int16)>, kgen.simd <Known(4), Known(int16)>) -> (kgen.simd <Known(4), Known(int16)>)>;
        hlcf.return r1_v1
    }
}
