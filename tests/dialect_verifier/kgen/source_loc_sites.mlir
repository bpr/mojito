builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(-1))>, mojito_source_sites: mojito.source_sites <[<Some("std/debug.mojo"), 12, 15, At<2, 3, "/src/std/debug.mojo">>, <Some("probe.mojo"), 34, 37, At<4, 5, "/src/probe.mojo">>, <Some("probe.mojo"), 56, 59, At<6, 7, "/src/probe.mojo">>]>, mojito_inlined_frames: builtin.integer <2: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !0;
        r1_v1 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(0))>, mojito_source_sites: mojito.source_sites <[<Some("std/debug.mojo"), 12, 15, At<2, 3, "/src/std/debug.mojo">>, <Some("probe.mojo"), 34, 37, At<4, 5, "/src/probe.mojo">>, <Some("probe.mojo"), 56, 59, At<6, 7, "/src/probe.mojo">>]>, mojito_inlined_frames: builtin.integer <2: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !1;
        r2_v2 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(1))>, mojito_source_sites: mojito.source_sites <[<Some("std/debug.mojo"), 12, 15, At<2, 3, "/src/std/debug.mojo">>, <Some("probe.mojo"), 34, 37, At<4, 5, "/src/probe.mojo">>, <Some("probe.mojo"), 56, 59, At<6, 7, "/src/probe.mojo">>]>, mojito_inlined_frames: builtin.integer <2: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !2;
        r3_v3 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(2))>, mojito_source_sites: mojito.source_sites <[<Some("std/debug.mojo"), 12, 15, At<2, 3, "/src/std/debug.mojo">>, <Some("probe.mojo"), 34, 37, At<4, 5, "/src/probe.mojo">>, <Some("probe.mojo"), 56, 59, At<6, 7, "/src/probe.mojo">>]>, mojito_inlined_frames: builtin.integer <2: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !3;
        r4_v4 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(9))>, mojito_source_sites: mojito.source_sites <[<Some("std/debug.mojo"), 12, 15, At<2, 3, "/src/std/debug.mojo">>, <Some("probe.mojo"), 34, 37, At<4, 5, "/src/probe.mojo">>, <Some("probe.mojo"), 56, 59, At<6, 7, "/src/probe.mojo">>]>, mojito_inlined_frames: builtin.integer <2: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !4;
        r5_v5 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(0))>, mojito_source_sites: mojito.source_sites <[]>, mojito_inlined_frames: builtin.integer <0: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !5;
        r6_v6 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(2))>, mojito_source_sites: mojito.source_sites <[]>, mojito_inlined_frames: builtin.integer <0: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !6;
        r7_v7 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(0))>, mojito_source_sites: mojito.source_sites <[<Some("lost.mojo"), 1, 4, Unplaced>]>, mojito_inlined_frames: builtin.integer <0: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !7;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0]]
!1 = [builtin_given_names = builtin.given_names [r1]]
!2 = [builtin_given_names = builtin.given_names [r2]]
!3 = [builtin_given_names = builtin.given_names [r3]]
!4 = [builtin_given_names = builtin.given_names [r4]]
!5 = @[fused[?, fused<mojito.span <70, 73, Absent>>["probe.mojo": line: 8, column: 1]]], [builtin_given_names = builtin.given_names [r5]]
!6 = @[fused[?, fused<mojito.span <70, 73, Absent>>["probe.mojo": line: 8, column: 1]]], [builtin_given_names = builtin.given_names [r6]]
!7 = [builtin_given_names = builtin.given_names [r7]]
