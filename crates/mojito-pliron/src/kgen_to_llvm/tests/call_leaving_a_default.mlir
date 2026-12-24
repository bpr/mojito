builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: mojito.index ):
        r1_v1 = kgen.call (r0_v0) [] [callee: kgen.func_symbol <"g", [] : kgen.generator <[], kgen.func <builtin.function <(mojito.index , mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Argument(Int("1"))>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(mojito.index ) -> (mojito.index )>;
        hlcf.return r1_v1
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier g, mojito_symbol: builtin.string "g", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index , mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index , mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Argument(Int("1"))>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(r0_v2: mojito.index , r1_v3: mojito.index ):
        hlcf.return r0_v2
    }
}
