builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(builtin.integer i1, mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(builtin.integer i1, mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: builtin.integer i1, r1_v1: mojito.index ):
        r3_v2 = hlcf.loop (r1_v1) [] []: <(mojito.index ) -> (mojito.index )>
        {
          ^block3v1(r2_v3: mojito.index ):
            hlcf.if (r0_v0) [] []: <(builtin.integer i1) -> ()>
            {
              ^block4v1():
                hlcf.break (r2_v3) [] []: <(mojito.index ) -> ()>
            }
            
            {
              ^block5v1():
                hlcf.yield () [] []: <() -> ()>
            };
            hlcf.continue (r2_v3) [] []: <(mojito.index ) -> ()>
        };
        hlcf.return r3_v2
    }
}
