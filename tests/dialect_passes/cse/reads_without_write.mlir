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
    kgen.func () [] [builtin_sym_name: builtin.identifier fields, mojito_symbol: builtin.string "fields", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Mut], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Pt" []>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Mut], <false, false>, <Default, [Plain], Plain>>, <[<"p", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r10_v0: kgen.pointer <lit.struct <"Pt" []>, Known(0)>) !0:
        r11_v1 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        r0_v2 = pop.load (r11_v1) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        r12_v3 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !3;
        r1_v4 = pop.load (r12_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        r2_v5 = pop.add (r0_v2, r1_v4) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r13_v6 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !6;
        r3_v7 = pop.load (r13_v6) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !7;
        r4_v8 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(5))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !8;
        r14_v9 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !9;
        pop.store (r4_v8, r14_v9) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r15_v10 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !10;
        r5_v11 = pop.load (r15_v10) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !11;
        r16_v12 = kgen.struct_gep (r10_v0) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !12;
        r6_v13 = pop.load (r16_v12) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !13;
        r7_v14 = pop.add (r2_v5, r3_v7) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !14;
        r8_v15 = pop.add (r7_v14, r5_v11) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !15;
        r9_v16 = pop.add (r8_v15, r6_v13) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !16;
        hlcf.return r9_v16
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r10]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
