builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: mojito.index ):
        r1_v1 = kgen.variant_create (r0_v0) [] [index: builtin.integer <0: i64>]: <(mojito.index ) -> (kgen.variant <mojito.index , mojito.index >)>;
        r2_v2 = mojito.variant_take (r1_v1) [] [index: builtin.integer <0: i64>]: <(kgen.variant <mojito.index , mojito.index >) -> (mojito.index )>;
        r3_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.variant <mojito.index , mojito.index >, Known(0)>)>;
        r4_v4 = pop.variant_bitcast (r3_v3) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <kgen.variant <mojito.index , mojito.index >, Known(0)>) -> (kgen.pointer <mojito.index , Known(0)>)>;
        pop.store (r2_v2, r4_v4) [] []: <(mojito.index , kgen.pointer <mojito.index , Known(0)>) -> ()>;
        hlcf.return r2_v2
    }
}
