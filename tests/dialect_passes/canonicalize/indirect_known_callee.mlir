builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier double, mojito_symbol: builtin.string "double", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r5_v0: kgen.simd <Known(1), Known(int)>) !0:
        r6_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r6_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r5_v0, r6_v1) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r1_v2 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !2;
        r2_v3 = mojito.literal_materialize (r1_v2) [] []: <(lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !3;
        r0_v4 = pop.load (r6_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        r3_v5 = pop.mul (r0_v4, r2_v3) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        hlcf.return r3_v5
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier generic_kept, mojito_symbol: builtin.string "generic_kept", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(r6_v6: kgen.simd <Known(1), Known(int)>) !6:
        r7_v7 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !7;
        pop.stack_alloc_lifetime_start (r7_v7) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r6_v6, r7_v7) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r8_v8 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !8;
        r1_v9 = pop.load (r7_v7) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        pop.stack_alloc_lifetime_start (r8_v8) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r1_v9, r8_v8) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r2_v10 = hlcf.loop () [] [label: builtin.string "inlined_cf_scope"]: <() -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block4v1():
            r3_v11 = kgen.param_constant () [] [value: kgen.param_expr <kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>> | Constant(FuncSymbol<"double" []>)>]: <() -> (kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>>)> !10;
            r4_v12 = pop.load (r8_v8) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !11;
            r5_v13 = kgen.call_indirect (r3_v11, r4_v12) [] [mojito_call_indirect: mojito.call_indirect <Some("__trait_dispatch.__call__$ov$$$KgenSimd$Int"), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>] {}>>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !12;
            hlcf.break (r5_v13) [] [label: builtin.string "inlined_cf_scope"]: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !13;
        hlcf.return r2_v10
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier outer_minus, mojito_symbol: builtin.string "outer$minus", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Some("outer"), kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(r5_v14: kgen.simd <Known(1), Known(int)>) !14:
        r6_v15 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !15;
        pop.stack_alloc_lifetime_start (r6_v15) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r5_v14, r6_v15) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r1_v16 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !16;
        r2_v17 = mojito.literal_materialize (r1_v16) [] []: <(lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !17;
        r0_v18 = pop.load (r6_v15) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !18;
        r3_v19 = pop.mul (r0_v18, r2_v17) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !19;
        hlcf.return r3_v19
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier outer, mojito_symbol: builtin.string "outer", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"k", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1(r9_v20: kgen.simd <Known(1), Known(int)>) !20:
        r10_v21 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !21;
        pop.stack_alloc_lifetime_start (r10_v21) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r9_v20, r10_v21) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r0_v22 = mojito.closure_make (r10_v21) [] [callee: kgen.func_symbol <"outer$plus", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Ref, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"k", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Capturing[<Local(0), false>], [Plain], Plain, []>>, <[<"y", PosOrKw, NotVararg, Absent>] {}>>)> !22;
        r1_v23 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !23;
        r2_v24 = mojito.literal_materialize (r1_v23) [] []: <(lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !24;
        r3_v25 = kgen.call_indirect (r0_v22, r2_v24) [] [mojito_call_indirect: mojito.call_indirect <Some("__trait_dispatch.__call__$ov$$$KgenSimd$Int"), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Capturing[<Local(0), false>], [Plain], Plain, []>>, <[<"y", PosOrKw, NotVararg, Absent>] {}>>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !25;
        r4_v26 = mojito.closure_make () [] [callee: kgen.func_symbol <"outer$minus", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <() -> (kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>)> !26;
        r5_v27 = kgen.call_indirect (r4_v26, r3_v25) [] [mojito_call_indirect: mojito.call_indirect <Some("__trait_dispatch.__call__$ov$$$KgenSimd$Int"), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !27;
        r6_v28 = pop.add (r3_v25, r5_v27) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !28;
        hlcf.return r6_v28
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier outer_plus, mojito_symbol: builtin.string "outer$plus", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Ref, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Ref, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"k", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Some("outer"), kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block7v1(r4_v29: kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>, r5_v30: kgen.simd <Known(1), Known(int)>) !29:
        r6_v31 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !30;
        pop.stack_alloc_lifetime_start (r6_v31) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r5_v30, r6_v31) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r2_v32 = mojito.pointer_convert (r4_v29) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !31;
        r1_v33 = pop.load (r2_v32) [] []: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !32;
        r0_v34 = pop.load (r6_v31) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !33;
        r3_v35 = pop.add (r0_v34, r1_v33) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !34;
        hlcf.return r3_v35
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r5]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r6]]
!2 = @[fused[?, fused<mojito.span <438, 439, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, fused<mojito.span <438, 439, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, fused<mojito.span <434, 435, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[?, fused<mojito.span <434, 439, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!6 = @[fused[?]], [builtin_given_names = builtin.given_names [r6]]
!7 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r7]]
!8 = @[name: "x$inline1", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r8]]
!9 = @[fused[?, fused<mojito.span <1026, 1027, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!10 = @[fused[?, fused<mojito.span <1012, 1028, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!11 = @[fused[?, fused<mojito.span <1012, 1028, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!12 = @[fused[?, fused<mojito.span <1012, 1028, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!13 = @[fused[?, fused<mojito.span <1012, 1028, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!14 = @[fused[?]], [builtin_given_names = builtin.given_names [r5]]
!15 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r6]]
!16 = @[fused[?, fused<mojito.span <438, 439, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!17 = @[fused[?, fused<mojito.span <438, 439, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!18 = @[fused[?, fused<mojito.span <434, 435, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!19 = @[fused[?, fused<mojito.span <434, 439, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!20 = @[fused[?]], [builtin_given_names = builtin.given_names [r9]]
!21 = @[name: "k", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r10]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!23 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!24 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!25 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!26 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!27 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!28 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!29 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4, r5]]
!30 = @[name: "y", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r6]]
!31 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!32 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!33 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!34 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
