builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier visit_mono_TInt, mojito_symbol: builtin.string "visit$mono$TInt", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"element", PosOrKw, NotVararg, Absent>] {}>>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"element", PosOrKw, NotVararg, Absent>] {}>>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"handler", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r2_v0: kgen.simd <Known(1), Known(int)>, r3_v1: kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"element", PosOrKw, NotVararg, Absent>] {}>>) !0:
        r4_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.store (r2_v0, r4_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r0_v3 = mojito.pointer_convert (r4_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !2;
        r1_v4 = kgen.call_indirect (r3_v1, r0_v3) [] [mojito_call_indirect: mojito.call_indirect <Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Thin, [Plain], Plain, []>>, <[<"element", PosOrKw, NotVararg, Absent>] {}>>, lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )> !3;
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2, r3]]
!1 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r4]]
!2 = @[fused[?, fused<mojito.span <120, 121, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, fused<mojito.span <112, 122, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
