builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>, Known(0)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>, <"x2", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>, Known(0)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>, Known(0)>, r6_v1: kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>, r7_v2: kgen.simd <Known(1), Known(int)>) !0:
        r1_v3 = mojito.pointer_convert (r0_v0) [] []: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !1;
        r4_v4 = hlcf.loop (r1_v3) [] [label: builtin.string "loop<0>"]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)>
        {
          ^block3v1(r3_v6: lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) !2:
            pop.store (r7_v2, r6_v1) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
            hlcf.break (r3_v6) [] [label: builtin.string "loop<0>"]: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> ()>
        } !3;
        r5_v5 = pop.load (r4_v4) [] []: <(lit.ref <kgen.simd <Known(1), Known(int)>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        hlcf.return r5_v5
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0, r6, r7]]
!1 = [builtin_given_names = builtin.given_names [r1]]
!2 = [builtin_given_names = builtin.given_names [r3]]
!3 = [builtin_given_names = builtin.given_names [r4]]
!4 = [builtin_given_names = builtin.given_names [r5]]
