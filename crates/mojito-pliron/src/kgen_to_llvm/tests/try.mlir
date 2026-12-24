builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(builtin.integer i1, mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(builtin.integer i1, mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: builtin.integer i1, r1_v1: mojito.index ):
        r2_v2 = lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Absent]>]: <() -> (mojito.index )>
        {
          ^block3v1():
            hlcf.if (r0_v0) [] []: <(builtin.integer i1) -> ()>
            {
              ^block4v1():
                lit.try_raise (r1_v1) [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <(mojito.index ) -> ()>
            }
            
            {
              ^block5v1():
                hlcf.yield () [] []: <() -> ()>
            };
            lit.try_yield (r1_v1) [] []: <(mojito.index ) -> ()>
        }
        
        {
          ^block6v1(v3: mojito.index ):
            lit.try_yield (v3) [] []: <(mojito.index ) -> ()>
        }
        
        {
          ^block7v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block8v1(r3_v4: mojito.index ):
            lit.try_yield (r3_v4) [] []: <(mojito.index ) -> ()>
        };
        hlcf.return r2_v2
    }
}
