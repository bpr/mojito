builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Bool" []>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: lit.struct <"Bool" []>):
        hlcf.if (r0_v0) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block3v1():
            hlcf.if_elifcond_yield (r0_v0) [] []: <(lit.struct <"Bool" []>) -> ()>
        }
        
        {
          ^block4v1():
            hlcf.yield () [] []: <() -> ()>
        };
        hlcf.return 
    }
}
