builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>, mojito.index , mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>, mojito.index , mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>, <"x2", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: kgen.simd <Known(1), Known(bool)>, r1_v1: mojito.index , r2_v2: mojito.index ):
        r3_v3 = mojito.not (r0_v0) [] []: <(kgen.simd <Known(1), Known(bool)>) -> (kgen.simd <Known(1), Known(bool)>)>;
        r4_v4 = pop.select (r3_v3, r1_v1, r2_v2) [] []: <(kgen.simd <Known(1), Known(bool)>, mojito.index , mojito.index ) -> (mojito.index )>;
        hlcf.return r4_v4
    }
}
