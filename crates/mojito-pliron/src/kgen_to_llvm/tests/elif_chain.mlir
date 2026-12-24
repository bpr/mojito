builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(builtin.integer i1, builtin.integer i1, mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(builtin.integer i1, builtin.integer i1, mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>, <"x2", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: builtin.integer i1, r1_v1: builtin.integer i1, r2_v2: mojito.index ):
        r3_v3 = hlcf.if (r0_v0) [] []: <(builtin.integer i1) -> (mojito.index )>
        {
          ^block3v1():
            hlcf.yield (r2_v2) [] []: <(mojito.index ) -> ()>
        }
        
        {
          ^block4v1(r5_v4: mojito.index ):
            hlcf.yield (r5_v4) [] []: <(mojito.index ) -> ()>
        }
        
        {
          ^block5v1():
            hlcf.if_elifcond_yield (r1_v1, r2_v2) [] []: <(builtin.integer i1, mojito.index ) -> ()>
        }
        
        {
          ^block6v1(r4_v5: mojito.index ):
            hlcf.yield (r4_v5) [] []: <(mojito.index ) -> ()>
        }
        
        {
          ^block7v1(r7_v6: mojito.index ):
            hlcf.if_elifcond_yield (r0_v0, r7_v6) [] []: <(builtin.integer i1, mojito.index ) -> ()>
        }
        
        {
          ^block8v1(r6_v7: mojito.index ):
            hlcf.yield (r6_v7) [] []: <(mojito.index ) -> ()>
        };
        hlcf.return r3_v3
    }
}
