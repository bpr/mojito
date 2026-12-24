builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_expr <kgen.simd <Known(1), Known(bool)> | Constant(Bool(true))>]]: <() -> ()>
        {
          ^block3v1():
            hlcf.comptime_yield () [] []: <() -> ()>
        }
        
        {
          ^block4v1():
            hlcf.comptime_yield () [] []: <() -> ()>
        };
        hlcf.return 
    }
}
