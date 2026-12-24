builtin.module @main 
  [mojito_artifact_version: mojito.artifact_version <2, 0>]
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        r0_v0 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(41))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !0;
        r1_v1 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(5))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !1;
        r2_v2 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
        r3_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>, Known(0)>)> !3;
        pop.stack_alloc_lifetime_start (r3_v3) [] []: <(kgen.pointer <kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>, Known(0)>) -> ()> !4;
        r4_v4 = kgen.struct_gep (r3_v3) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !5;
        r5_v5 = kgen.struct_gep (r3_v3) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !6;
        r6_v6 = kgen.struct_gep (r3_v3) [] [index: builtin.integer <2: i64>]: <(kgen.pointer <kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !7;
        pop.store (r0_v0, r4_v4) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !8;
        pop.store (r1_v1, r5_v5) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !9;
        pop.store (r2_v2, r6_v6) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !10;
        r7_v7 = pop.load (r4_v4) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !11;
        r8_v8 = pop.load (r5_v5) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !12;
        r9_v9 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.variant <kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>>, Known(0)>)> !13;
        pop.stack_alloc_lifetime_start (r9_v9) [] []: <(kgen.pointer <kgen.variant <kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>>, Known(0)>) -> ()> !14;
        r10_v10 = pop.variant_discr_gep (r9_v9) [] []: <(kgen.pointer <kgen.variant <kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(uint32)>, Known(0)>)> !15;
        r11_v11 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(uint32)> | Constant(Simd<uint32 [Int("1")]>)>]: <() -> (kgen.simd <Known(1), Known(uint32)>)> !16;
        pop.store (r11_v11, r10_v10) [] []: <(kgen.simd <Known(1), Known(uint32)>, kgen.pointer <kgen.simd <Known(1), Known(uint32)>, Known(0)>) -> ()> !17;
        r12_v12 = pop.variant_bitcast (r9_v9) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <kgen.variant <kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !18;
        pop.store (r8_v8, r12_v12) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !19;
        r13_v13 = pop.load (r9_v9) [] []: <(kgen.pointer <kgen.variant <kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>>, Known(0)>) -> (kgen.variant <kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>>)> !20;
        r14_v14 = kgen.variant_get (r13_v13) [] [index: builtin.integer <1: i64>]: <(kgen.variant <kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>>) -> (kgen.simd <Known(1), Known(int)>)> !21;
        r15_v15 = pop.load (r3_v3) [] []: <(kgen.pointer <kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>, Known(0)>) -> (kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>)> !22;
        r16_v16 = kgen.struct_extract (r15_v15) [] [index: kgen.param_expr <mojito.index  | Constant(Int(2))>]: <(kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>) -> (kgen.simd <Known(1), Known(int)>)> !23;
        pop.stack_alloc_lifetime_end (r3_v3, r9_v9) [] []: <(kgen.pointer <kgen.struct <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>)>, Known(0)>, kgen.pointer <kgen.variant <kgen.simd <Known(1), Known(bool)>, kgen.simd <Known(1), Known(int)>>, Known(0)>) -> ()> !24;
        r17_v17 = pop.add (r7_v7, r14_v14) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !25;
        r18_v18 = pop.add (r17_v17, r16_v16) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !26;
        r19_v19 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(48))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !27;
        r20_v20 = pop.sub (r18_v18, r19_v19) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !28;
        r21_v21 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !29;
        r22_v22 = pop.floordiv (r21_v21, r20_v20) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !30;
        hlcf.return r22_v22
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!4 = @[fused[?, ?]], []
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!8 = @[fused[?, ?]], []
!9 = @[fused[?, ?]], []
!10 = @[fused[?, ?]], []
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!14 = @[fused[?, ?]], []
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r10]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!17 = @[fused[?, ?]], []
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!19 = @[fused[?, ?]], []
!20 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!23 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!24 = @[fused[?, ?]], []
!25 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!26 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!27 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r19]]
!28 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r20]]
!29 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r21]]
!30 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r22]]
