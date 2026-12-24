builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: mojito.index ):
        r3_v1 = hlcf.match () [] []: <() -> (mojito.index )>
        {
          ^block3v1(r2_v2: mojito.index ):
            hlcf.yield (r2_v2) [] []: <(mojito.index ) -> ()>
        }
        
        {
          ^block4v1():
            hlcf.match_next (r0_v0) [] []: <(mojito.index ) -> ()>
        }
        
        {
          ^block5v1(r1_v3: mojito.index ):
            hlcf.match_complete (r1_v3) [] []: <(mojito.index ) -> ()>
        };
        hlcf.return r3_v1
    }
}
