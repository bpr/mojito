builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bool, mojito_symbol: builtin.string "Bool", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$enum$like$EnumLike", "Floatable", "Hashable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.bool", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Known(1), Known(bool)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block3v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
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
    kgen.func () [] [builtin_sym_name: builtin.identifier add, mojito_symbol: builtin.string "add", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r3_v0: kgen.simd <Known(1), Known(int)>, r5_v1: kgen.simd <Known(1), Known(int)>) !0:
        r4_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r4_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !2;
        pop.store (r3_v0, r4_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !3;
        r6_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !4;
        pop.stack_alloc_lifetime_start (r6_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !5;
        pop.store (r5_v1, r6_v3) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !6;
        r0_v4 = pop.load (r4_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !7;
        r1_v5 = pop.load (r6_v3) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
        r2_v6 = pop.add (r0_v4, r1_v5) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        hlcf.return r2_v6
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier kept, mojito_symbol: builtin.string "kept", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(r4_v7: kgen.simd <Known(1), Known(int)>) !10:
        r5_v8 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !11;
        pop.stack_alloc_lifetime_start (r5_v8) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !12;
        pop.store (r4_v7, r5_v8) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !13;
        r2_v9 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !14;
        r0_v10 = pop.load (r5_v8) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !15;
        r3_v11 = pop.mul (r0_v10, r2_v9) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !16;
        hlcf.return r3_v11
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier fact, mojito_symbol: builtin.string "fact", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block12v1(r15_v12: kgen.simd <Known(1), Known(int)>) !17:
        r16_v13 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !18;
        pop.stack_alloc_lifetime_start (r16_v13) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !19;
        pop.store (r15_v12, r16_v13) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !20;
        r2_v14 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !21;
        r0_v15 = pop.load (r16_v13) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !22;
        r14_v16 = pop.cmp (r0_v15, r2_v14) [] [pred: kgen.cmp_pred <Le>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(bool)>)> !23;
        r3_v17 = kgen.struct_create (r14_v16) [] []: <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)> !24;
        r13_v18 = hlcf.if (r3_v17) [] []: <(lit.struct <"Bool" []>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block13v1():
            hlcf.yield (r2_v14) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        }
        
        {
          ^block14v1():
            r7_v19 = pop.load (r16_v13) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !25;
            r10_v20 = pop.sub (r7_v19, r2_v14) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !26;
            r11_v21 = kgen.call (r10_v20) [] [callee: kgen.func_symbol <"fact", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !27;
            r6_v22 = pop.load (r16_v13) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !28;
            r12_v23 = pop.mul (r6_v22, r11_v21) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !29;
            hlcf.yield (r12_v23) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !30;
        hlcf.return r13_v18
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier print, mojito_symbol: builtin.string "print", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block15v1(r0_v24: kgen.simd <Known(1), Known(int)>) !31:
        r1_v25 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !32;
        pop.stack_alloc_lifetime_start (r1_v25) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r0_v24, r1_v25) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block16v1():
        r1_v26 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !33;
        r3_v27 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !34;
        r4_v28 = kgen.call (r1_v26, r3_v27) [] [callee: kgen.func_symbol <"add", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !35;
        r6_v29 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(3))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !36;
        r7_v30 = kgen.call (r6_v29) [] [callee: kgen.func_symbol <"kept", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !37;
        r8_v31 = pop.add (r4_v28, r7_v30) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !38;
        r10_v32 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(4))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !39;
        r11_v33 = kgen.call (r10_v32) [] [callee: kgen.func_symbol <"fact", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !40;
        r12_v34 = pop.add (r8_v31, r11_v33) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !41;
        r13_v35 = kgen.call (r12_v34) [] [callee: kgen.func_symbol <"print", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )> !42;
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3, r5]]
!1 = @[name: "a", loc: (fused[fused<mojito.span <43, 44, Absent>>["cases.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r4]]
!2 = @[fused[fused<mojito.span <43, 44, Absent>>["cases.mojo": line: 0, column: 0]]], []
!3 = @[fused[fused<mojito.span <43, 44, Absent>>["cases.mojo": line: 0, column: 0]]], []
!4 = @[name: "b", loc: (fused[fused<mojito.span <47, 48, Absent>>["cases.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r6]]
!5 = @[fused[fused<mojito.span <47, 48, Absent>>["cases.mojo": line: 0, column: 0]]], []
!6 = @[fused[fused<mojito.span <47, 48, Absent>>["cases.mojo": line: 0, column: 0]]], []
!7 = @[fused[fused<mojito.span <43, 44, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <43, 44, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!8 = @[fused[fused<mojito.span <47, 48, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <47, 48, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!9 = @[fused[fused<mojito.span <43, 48, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <43, 48, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!10 = @[fused[?]], [builtin_given_names = builtin.given_names [r4]]
!11 = @[name: "a", loc: (fused[fused<mojito.span <98, 99, Absent>>["cases.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r5]]
!12 = @[fused[fused<mojito.span <98, 99, Absent>>["cases.mojo": line: 0, column: 0]]], []
!13 = @[fused[fused<mojito.span <98, 99, Absent>>["cases.mojo": line: 0, column: 0]]], []
!14 = @[fused[fused<mojito.span <102, 103, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <102, 103, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!15 = @[fused[fused<mojito.span <98, 99, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <98, 99, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!16 = @[fused[fused<mojito.span <98, 103, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <98, 103, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!17 = @[fused[?]], [builtin_given_names = builtin.given_names [r15]]
!18 = @[name: "n", loc: (fused[fused<mojito.span <138, 139, Absent>>["cases.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r16]]
!19 = @[fused[fused<mojito.span <138, 139, Absent>>["cases.mojo": line: 0, column: 0]]], []
!20 = @[fused[fused<mojito.span <138, 139, Absent>>["cases.mojo": line: 0, column: 0]]], []
!21 = @[fused[fused<mojito.span <143, 144, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <143, 144, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!22 = @[fused[fused<mojito.span <138, 139, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <138, 139, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!23 = @[fused[fused<mojito.span <138, 144, Absent>>["cases.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r14]]
!24 = @[fused[fused<mojito.span <138, 144, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <138, 144, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!25 = @[fused[?, fused<mojito.span <183, 184, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!26 = @[fused[?, fused<mojito.span <183, 188, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!27 = @[fused[?, fused<mojito.span <178, 189, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!28 = @[fused[?, fused<mojito.span <174, 175, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!29 = @[fused[?, fused<mojito.span <174, 189, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!30 = @[fused[?, fused<mojito.span <161, 162, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
!31 = @[fused[?]], [builtin_given_names = builtin.given_names [r0]]
!32 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r1]]
!33 = @[fused[fused<mojito.span <218, 219, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <218, 219, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!34 = @[fused[fused<mojito.span <221, 222, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <221, 222, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!35 = @[fused[fused<mojito.span <214, 223, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <214, 223, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!36 = @[fused[fused<mojito.span <231, 232, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <231, 232, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!37 = @[fused[fused<mojito.span <226, 233, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <226, 233, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!38 = @[fused[fused<mojito.span <214, 233, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <214, 233, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!39 = @[fused[fused<mojito.span <241, 242, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <241, 242, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!40 = @[fused[fused<mojito.span <236, 243, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <236, 243, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!41 = @[fused[fused<mojito.span <214, 243, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <214, 243, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!42 = @[fused[fused<mojito.span <208, 244, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <208, 244, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
