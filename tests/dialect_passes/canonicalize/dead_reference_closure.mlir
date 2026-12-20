builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier apply, mojito_symbol: builtin.string "apply", funcTypeGenerator: builtin.type kgen.generator <[kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>>], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"f", PosOrKw, NotVararg, Absent>] {}>, [Value<"apply", 0>]>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r3_v0: kgen.simd <Known(1), Known(int)>) !0:
        r4_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r4_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r3_v0, r4_v1) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r0_v2 = kgen.param_constant () [] [value: kgen.param_expr <kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>> | DeclRef(<"apply", 0, "f">)>]: <() -> (kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>>)> !2;
        r1_v3 = pop.load (r4_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !3;
        r2_v4 = kgen.call_indirect (r0_v2, r1_v3) [] [mojito_call_indirect: mojito.call_indirect <Some("__trait_dispatch.__call__$ov$$$KgenSimd$Int"), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        hlcf.return r2_v4
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier outer, mojito_symbol: builtin.string "outer", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"k", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(r12_v5: kgen.simd <Known(1), Known(int)>) !5:
        r13_v6 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !6;
        pop.stack_alloc_lifetime_start (r13_v6) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r12_v5, r13_v6) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r0_v7 = mojito.closure_make (r13_v6) [] [callee: kgen.func_symbol <"outer$plus", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Ref, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"k", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Capturing[<Local(130), false>], [Plain], Plain, []>>, <[<"y", PosOrKw, NotVararg, Absent>] {}>>)> !7;
        r1_v8 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !8;
        r2_v9 = mojito.literal_materialize (r1_v8) [] []: <(lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        r4_v10 = mojito.value_copy (r0_v7) [] []: <(kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Capturing[<Local(130), false>], [Plain], Plain, []>>, <[<"y", PosOrKw, NotVararg, Absent>] {}>>) -> (kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Capturing[<Local(130), false>], [Plain], Plain, []>>, <[<"y", PosOrKw, NotVararg, Absent>] {}>>)> !10;
        r9_v11 = mojito.pointer_convert (r13_v6) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !11;
        r8_v12 = pop.load (r9_v11) [] []: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !12;
        r3_v13 = pop.add (r2_v9, r8_v12) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !13;
        hlcf.return r3_v13
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier outer_plus, mojito_symbol: builtin.string "outer$plus", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Ref, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"k", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Some("outer"), kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(r4_v14: kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>, r5_v15: kgen.simd <Known(1), Known(int)>) !14:
        r6_v16 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !15;
        pop.stack_alloc_lifetime_start (r6_v16) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r5_v15, r6_v16) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r2_v17 = mojito.pointer_convert (r4_v14) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !16;
        r1_v18 = pop.load (r2_v17) [] []: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !17;
        r0_v19 = pop.load (r6_v16) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !18;
        r3_v20 = pop.add (r0_v19, r1_v18) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !19;
        hlcf.return r3_v20
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r4]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!5 = @[fused[?]], [builtin_given_names = builtin.given_names [r12]]
!6 = @[name: "k", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r13]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4, r5]]
!15 = @[name: "y", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r6]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
