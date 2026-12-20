builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier dead_lanes, mojito_symbol: builtin.string "dead_lanes", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(4), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r5_v0: kgen.simd <Known(4), Known(int32)>, r7_v1: kgen.simd <Known(1), Known(int32)>) !0:
        r6_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(4), Known(int32)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r6_v2) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(int32)>, Known(0)>) -> ()>;
        pop.store (r5_v0, r6_v2) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.pointer <kgen.simd <Known(4), Known(int32)>, Known(0)>) -> ()>;
        r8_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int32)>, Known(0)>)> !2;
        pop.stack_alloc_lifetime_start (r8_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int32)>, Known(0)>) -> ()>;
        pop.store (r7_v1, r8_v3) [] []: <(kgen.simd <Known(1), Known(int32)>, kgen.pointer <kgen.simd <Known(1), Known(int32)>, Known(0)>) -> ()>;
        r0_v4 = pop.load (r6_v2) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(int32)>, Known(0)>) -> (kgen.simd <Known(4), Known(int32)>)> !3;
        r1_v5 = pop.load (r8_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int32)>, Known(0)>) -> (kgen.simd <Known(1), Known(int32)>)> !4;
        r2_v6 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !5;
        r3_v7 = pop.simd_insertelement (r0_v4, r1_v5, r2_v6) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(4), Known(int32)>)> !6;
        r4_v8 = pop.simd_extractelement (r3_v7, r2_v6) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int32)>)> !7;
        hlcf.return r0_v4
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5, r7]]
!1 = @[name: "a", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r6]]
!2 = @[name: "b", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r8]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
