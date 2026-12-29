builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Pt, mojito_symbol: builtin.string "Pt", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Copyable", "Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)], [Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "x", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "y", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block3v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block4v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block5v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block6v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block7v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block8v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier regions, mojito_symbol: builtin.string "regions", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>, kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Mut, Unspelled], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Pt" []>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Mut, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"p", PosOrKw, NotVararg, Absent>, <"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r10_v0: kgen.pointer <lit.struct <"Pt" []>, Known(0)>, r11_v1: kgen.pointer <lit.struct <"Bool" []>, Known(0)>) !0:
        r12_v2 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        r0_v3 = pop.load (r12_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        r1_v4 = pop.load (r11_v1) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !3;
        hlcf.if (r1_v4) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block11v1():
            r13_v11 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !4;
            r2_v12 = pop.load (r13_v11) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
            r14_v13 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !6;
            r3_v14 = pop.load (r14_v13) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !7;
            r4_v15 = pop.add (r2_v12, r3_v14) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block12v1():
            hlcf.yield () [] []: <() -> ()>
        };
        r15_v5 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !9;
        r5_v6 = pop.load (r15_v5) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !10;
        hlcf.if (r1_v4) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block13v1():
            r6_v16 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !11;
            r16_v17 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !12;
            pop.store (r6_v16, r16_v17) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block14v1():
            hlcf.yield () [] []: <() -> ()>
        };
        r17_v7 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !13;
        r7_v8 = pop.load (r17_v7) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !14;
        r8_v9 = pop.add (r0_v3, r5_v6) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !15;
        r9_v10 = pop.add (r8_v9, r7_v8) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !16;
        hlcf.return r9_v10
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r10, r11]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
