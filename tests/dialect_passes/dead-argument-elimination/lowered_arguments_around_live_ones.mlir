builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, OwnedInMem, Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, OwnedInMem, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain, Plain], Plain, []>>, <[<"dead_first", Pos, NotVararg, Absent>, <"live_first", PosOrKw, NotVararg, Absent>, <"dead_last", PosOrKw, NotVararg, Argument(Int("3"))>, <"live_last", Kw, NotVararg, Argument(Int("4"))>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: kgen.simd <Known(1), Known(int)>, r1_v1: kgen.simd <Known(1), Known(int)>, r2_v2: kgen.simd <Known(1), Known(int)>, r3_v3: kgen.simd <Known(1), Known(int)>) !0:
        r4_v4 = pop.add (r1_v1, r3_v3) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !1;
        hlcf.return r4_v4
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1():
        r0_v5 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
        r1_v6 = kgen.call (r0_v5, r0_v5, r0_v5, r0_v5) [] [callee: kgen.func_symbol <"f", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, OwnedInMem, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain, Plain], Plain, []>>, <[<"dead_first", Pos, NotVararg, Absent>, <"live_first", PosOrKw, NotVararg, Absent>, <"dead_last", PosOrKw, NotVararg, Argument(Int("3"))>, <"live_last", Kw, NotVararg, Argument(Int("4"))>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !3;
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier __toplevel__, mojito_symbol: builtin.string "__toplevel__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_body: mojito.body <Absent, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <0, 5, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <10, 15, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <20, 25, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <30, 35, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0, r1, r2, r3]]
!1 = @[fused[?, fused<mojito.span <40, 45, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!2 = @[fused[?, fused<mojito.span <0, 5, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, fused<mojito.span <10, 15, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
