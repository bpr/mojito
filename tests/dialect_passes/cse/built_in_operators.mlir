builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier square_sum, mojito_symbol: builtin.string "square_sum", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r7_v0: kgen.simd <Known(1), Known(int)>, r9_v1: kgen.simd <Known(1), Known(int)>) !0:
        r8_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r8_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r7_v0, r8_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r10_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !2;
        pop.stack_alloc_lifetime_start (r10_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r9_v1, r10_v3) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r0_v4 = pop.load (r8_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !3;
        r1_v5 = pop.load (r10_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        r2_v6 = pop.mul (r0_v4, r1_v5) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r3_v7 = pop.load (r8_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !6;
        r4_v8 = pop.load (r10_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !7;
        r5_v9 = pop.mul (r3_v7, r4_v8) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
        r6_v10 = pop.add (r2_v6, r5_v9) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        hlcf.return r6_v10
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier both_less, mojito_symbol: builtin.string "both_less", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Comparable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"both_less", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>, Known(0)>, kgen.pointer <kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>, Known(0)>) -> (lit.struct <"Bool" []>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(r7_v11: kgen.pointer <kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>, Known(0)>, r8_v12: kgen.pointer <kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>, Known(0)>) !10:
        r0_v13 = pop.load (r7_v11) [] []: <(kgen.pointer <kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>, Known(0)>) -> (kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>)> !11;
        r1_v14 = pop.load (r8_v12) [] []: <(kgen.pointer <kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>, Known(0)>) -> (kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>)> !12;
        r2_v15 = mojito.operator_call (r0_v13, r1_v14) [] [mojito_operator_call: mojito.operator_call <"<", "__trait_dispatch.__lt__$ov$Self", Absent>]: <(kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>, kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>) -> (lit.struct <"Bool" []>)> !13;
        r5_v16 = mojito.operator_call (r0_v13, r1_v14) [] [mojito_operator_call: mojito.operator_call <"<", "__trait_dispatch.__lt__$ov$Self", Absent>]: <(kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>, kgen.param <Binder<<"both_less", 0, "T"> ["Comparable"]; ; >>) -> (lit.struct <"Bool" []>)> !14;
        r6_v17 = pop.cmp (r2_v15, r5_v16) [] [pred: kgen.cmp_pred <Eq>]: <(lit.struct <"Bool" []>, lit.struct <"Bool" []>) -> (lit.struct <"Bool" []>)> !15;
        hlcf.return r6_v17
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7, r9]]
!1 = @[name: "a", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r8]]
!2 = @[name: "b", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r10]]
!3 = @[fused[?, fused<mojito.span <51, 52, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[?, fused<mojito.span <55, 56, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?, fused<mojito.span <51, 56, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!6 = @[fused[?, fused<mojito.span <61, 62, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!7 = @[fused[?, fused<mojito.span <65, 66, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!8 = @[fused[?, fused<mojito.span <61, 66, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!9 = @[fused[?, fused<mojito.span <51, 67, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7, r8]]
!11 = @[fused[?, fused<mojito.span <131, 132, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!12 = @[fused[?, fused<mojito.span <135, 136, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!13 = @[fused[?, fused<mojito.span <131, 136, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!14 = @[fused[?, fused<mojito.span <142, 147, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!15 = @[fused[?, fused<mojito.span <131, 148, Absent>>["case.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
