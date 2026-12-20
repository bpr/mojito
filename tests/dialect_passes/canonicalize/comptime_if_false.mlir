builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier comptime_false, mojito_symbol: builtin.string "comptime_false", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r5_v0: kgen.simd <Known(1), Known(int)>) !0:
        r6_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r6_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r5_v0, r6_v1) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r3_v2 = hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_expr <kgen.simd <Known(1), Known(bool)> | Constant(Bool(false))>]]: <() -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block3v1():
            r0_v4 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
            r2_v5 = kgen.call (r0_v4) [] [callee: kgen.func_symbol <"print", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )> !3;
            hlcf.comptime_yield (r0_v4) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block4v1():
            r1_v6 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !4;
            hlcf.comptime_yield (r1_v6) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !5;
        r4_v3 = pop.add (r3_v2, r3_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !6;
        hlcf.return r4_v3
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print, mojito_symbol: builtin.string "print", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r5]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r6]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
