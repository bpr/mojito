builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: mojito.index ):
        r1_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <mojito.index , Known(0)>)>;
        pop.store (r0_v0, r1_v1) [] []: <(mojito.index , kgen.pointer <mojito.index , Known(0)>) -> ()>;
        r2_v2 = pop.load (r1_v1) [] []: <(kgen.pointer <mojito.index , Known(0)>) -> (mojito.index )>;
        hlcf.return r2_v2
    }
}
