builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier unread_payload, mojito_symbol: builtin.string "unread_payload", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <kgen.variant <kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(float32)>>, Known(0)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <kgen.variant <kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(float32)>>, Known(0)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"p", PosOrKw, NotVararg, Absent>, <"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: kgen.pointer <kgen.variant <kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(float32)>>, Known(0)>, r1_v1: kgen.simd <Known(1), Known(int32)>) !0:
        r2_v2 = pop.load (r0_v0) [] []: <(kgen.pointer <kgen.variant <kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(float32)>>, Known(0)>) -> (kgen.variant <kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(float32)>>)> !1;
        r3_v3 = kgen.variant_get (r2_v2) [] [index: builtin.integer <1: i64>]: <(kgen.variant <kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(float32)>>) -> (kgen.simd <Known(1), Known(float32)>)> !2;
        hlcf.return r1_v1
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0, r1]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
