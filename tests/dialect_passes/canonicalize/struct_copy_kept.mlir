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
    kgen.generator () [] [builtin_sym_name: builtin.identifier take, mojito_symbol: builtin.string "take", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Pt" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"p", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r7_v0: kgen.pointer <lit.struct <"Pt" []>, Known(0)>) !0:
        r1_v1 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("10"))>)]> | Constant(IntLiteral("10"))>]: <() -> (lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("10"))>)]>)> !1;
        r2_v2 = mojito.literal_materialize (r1_v1) [] []: <(lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("10"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        r8_v3 = kgen.struct_gep (r7_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !3;
        r0_v4 = pop.load (r8_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        r3_v5 = pop.mul (r0_v4, r2_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r9_v6 = kgen.struct_gep (r7_v0) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !6;
        r4_v7 = pop.load (r9_v6) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !7;
        r5_v8 = pop.add (r3_v5, r4_v7) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
        hlcf.return r5_v8
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier passed_kept, mojito_symbol: builtin.string "passed_kept", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(r14_v9: kgen.simd <Known(1), Known(int)>) !9:
        r15_v10 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !10;
        pop.stack_alloc_lifetime_start (r15_v10) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r14_v9, r15_v10) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r16_v11 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Pt" []>, Known(0)>)> !11;
        r1_v12 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !12;
        r2_v13 = mojito.literal_materialize (r1_v12) [] []: <(lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !13;
        r0_v14 = pop.load (r15_v10) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !14;
        r17_v15 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Pt" []>, Known(0)>)> !15;
        pop.stack_alloc_lifetime_start (r17_v15) [] []: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> ()>;
        r18_v16 = kgen.call (r0_v14, r2_v13, r17_v15) [] [callee: kgen.func_symbol <"Pt.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, lit.struct <"Pt" []>) -> (kgen.none )>, <[Unspelled, Unspelled, ByrefResult], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (kgen.none )> !16;
        r3_v17 = pop.load (r17_v15) [] []: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (lit.struct <"Pt" []>)> !17;
        pop.stack_alloc_lifetime_end (r17_v15) [] []: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> ()>;
        r8_v18 = mojito.field_get (r3_v17) [] [field: builtin.string "x"]: <(lit.struct <"Pt" []>) -> (kgen.simd <Known(1), Known(int)>)> !18;
        r9_v19 = mojito.field_get (r3_v17) [] [field: builtin.string "y"]: <(lit.struct <"Pt" []>) -> (kgen.simd <Known(1), Known(int)>)> !19;
        r4_v20 = kgen.struct_create (r8_v18, r9_v19) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Pt" []>)> !20;
        pop.stack_alloc_lifetime_start (r16_v11) [] []: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> ()>;
        pop.store (r4_v20, r16_v11) [] []: <(lit.struct <"Pt" []>, kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> ()>;
        r13_v21 = mojito.pointer_convert (r16_v11) [] []: <(kgen.pointer <lit.struct <"Pt" []>, Known(0)>) -> (lit.ref <lit.struct <"Pt" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !21;
        r5_v22 = kgen.call (r13_v21) [] [callee: kgen.func_symbol <"take", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Pt" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"p", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Pt" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !22;
        r7_v23 = pop.add (r5_v22, r8_v18) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !23;
        hlcf.return r7_v23
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Pt___init__, mojito_symbol: builtin.string "Pt.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, lit.struct <"Pt" []>) -> (kgen.none )>, <[Unspelled, Unspelled, ByrefResult], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, lit.struct <"Pt" []>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r7]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!9 = @[fused[?]], [builtin_given_names = builtin.given_names [r14]]
!10 = @[name: "a", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r15]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!20 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!23 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
