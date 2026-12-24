builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(-42))>]: <() -> (kgen.simd <Known(1), Known(int)>)>;
        r1_v1 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(float64)> | Constant(Float(4609434218613702656))>]: <() -> (kgen.simd <Known(1), Known(float64)>)>;
        r2_v2 = kgen.is_run_in_comptime_interpreter () [] []: <() -> (kgen.simd <Known(1), Known(bool)>)>;
        r3_v3 = kgen.param_constant () [] [value: interp.uninitmem <kgen.simd <Known(1), Known(int)>>]: <() -> (kgen.simd <Known(1), Known(int)>)>;
        hlcf.return r0_v0
    }
}
