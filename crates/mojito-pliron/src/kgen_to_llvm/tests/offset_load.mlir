builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <mojito.index , Known(0)>, kgen.simd <Known(1), Known(int)>) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <mojito.index , Known(0)>, kgen.simd <Known(1), Known(int)>) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: kgen.pointer <mojito.index , Known(0)>, r1_v1: kgen.simd <Known(1), Known(int)>):
        r2_v2 = pop.offset (r0_v0, r1_v1) [] []: <(kgen.pointer <mojito.index , Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.pointer <mojito.index , Known(0)>)>;
        r3_v3 = pop.load (r2_v2) [] []: <(kgen.pointer <mojito.index , Known(0)>) -> (mojito.index )>;
        hlcf.return r3_v3
    }
}
