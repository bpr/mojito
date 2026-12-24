builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index , builtin.integer i1) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index , builtin.integer i1) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: mojito.index , r1_v1: builtin.integer i1):
        r2_v2 = hlcf.if (r1_v1) [] []: <(builtin.integer i1) -> (mojito.index )>
        {
          ^block3v1():
            r3_v3 = index.add (r0_v0, r0_v0) [] []: <(mojito.index , mojito.index ) -> (mojito.index )>;
            hlcf.yield (r3_v3) [] []: <(mojito.index ) -> ()>
        }
        
        {
          ^block4v1():
            hlcf.yield (r0_v0) [] []: <(mojito.index ) -> ()>
        };
        hlcf.return r2_v2
    }
}
