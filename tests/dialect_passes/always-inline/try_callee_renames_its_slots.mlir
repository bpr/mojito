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
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Fail, mojito_symbol: builtin.string "Fail", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"cases", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block10v1():
        lit.struct_field () [] [name: builtin.string "code", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block11v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block12v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block13v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block14v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block15v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block16v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block17v1():
            
        }
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier source, mojito_symbol: builtin.string "source", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block18v1():
        r0_v0 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !0;
        hlcf.return r0_v0
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier note, mojito_symbol: builtin.string "note", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block19v1():
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier checked, mojito_symbol: builtin.string "checked", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <true, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, lit.struct <"Fail" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, ByrefError], <true, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Some(9), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block20v1(r7_v1: kgen.simd <Known(1), Known(int)>) !1:
        r8_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !2;
        pop.stack_alloc_lifetime_start (r8_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r7_v1, r8_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r9_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Fail" []>, Known(0)>)> !3;
        r1_v4 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !4;
        r0_v5 = pop.load (r8_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r2_v6 = pop.cmp (r0_v5, r1_v4) [] [pred: kgen.cmp_pred <Lt>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(bool)>)> !6;
        r3_v7 = kgen.struct_create (r2_v6) [] []: <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)> !7;
        hlcf.if (r3_v7) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block21v1():
            r4_v9 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !8;
            r5_v10 = kgen.struct_create (r4_v9) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Fail" []>)> !9;
            pop.store (r5_v10, r9_v3) [] []: <(lit.struct <"Fail" []>, kgen.pointer <lit.struct <"Fail" []>, Known(0)>) -> ()>;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block22v1():
            hlcf.yield () [] []: <() -> ()>
        };
        r6_v8 = pop.load (r8_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !10;
        hlcf.return r6_v8
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier probe, mojito_symbol: builtin.string "probe", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <1: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block23v1(r6_v11: kgen.simd <Known(1), Known(int)>) !11:
        r7_v12 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !12;
        pop.stack_alloc_lifetime_start (r7_v12) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r6_v11, r7_v12) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r8_v13 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Fail" []>, Known(0)>)> !13;
        r9_v14 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !14;
        r3_v15 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !15;
        pop.stack_alloc_lifetime_start (r9_v14) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r3_v15, r9_v14) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Some(8)]>]: <() -> ()>
        {
          ^block24v1():
            r0_v17 = pop.load (r7_v12) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !16;
            pop.stack_alloc_lifetime_start (r8_v13) [] []: <(kgen.pointer <lit.struct <"Fail" []>, Known(0)>) -> ()>;
            r2_v18, r1_v19 = kgen.call (r0_v17, r8_v13) [] [callee: kgen.func_symbol <"checked", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, lit.struct <"Fail" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, ByrefError], <true, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <lit.struct <"Fail" []>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.simd <Known(1), Known(int)>)> !17;
            hlcf.if (r2_v18) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block25v1():
                lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
            }
            
            {
              ^block26v1():
                hlcf.yield () [] []: <() -> ()>
            };
            pop.stack_alloc_lifetime_start (r9_v14) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
            pop.store (r1_v19, r9_v14) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block27v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block28v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block29v1():
            r4_v20 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(-1))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !18;
            pop.stack_alloc_lifetime_start (r9_v14) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
            pop.store (r4_v20, r9_v14) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
            lit.try_yield () [] []: <() -> ()>
        };
        r5_v16 = pop.load (r9_v14) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !19;
        hlcf.return r5_v16
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier print, mojito_symbol: builtin.string "print", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block30v1(r0_v21: kgen.simd <Known(1), Known(int)>) !20:
        r1_v22 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !21;
        pop.stack_alloc_lifetime_start (r1_v22) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        pop.store (r0_v21, r1_v22) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block31v1():
        r6_v23 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Fail" []>, Known(0)>)> !22;
        lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Some(6)]>]: <() -> ()>
        {
          ^block32v1():
            r0_v24 = kgen.call () [] [callee: kgen.func_symbol <"source", [] : kgen.generator <[], kgen.func <builtin.function <() -> (kgen.simd <Known(1), Known(int)>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (kgen.simd <Known(1), Known(int)>)> !23;
            r3_v25 = kgen.call (r0_v24) [] [callee: kgen.func_symbol <"probe", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !24;
            pop.stack_alloc_lifetime_start (r6_v23) [] []: <(kgen.pointer <lit.struct <"Fail" []>, Known(0)>) -> ()>;
            r2_v26, r1_v27 = kgen.call (r3_v25, r6_v23) [] [callee: kgen.func_symbol <"checked", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, lit.struct <"Fail" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, ByrefError], <true, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <lit.struct <"Fail" []>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.simd <Known(1), Known(int)>)> !25;
            hlcf.if (r2_v26) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block33v1():
                lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
            }
            
            {
              ^block34v1():
                hlcf.yield () [] []: <() -> ()>
            };
            r4_v28 = kgen.call (r1_v27) [] [callee: kgen.func_symbol <"print", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.simd <Known(1), Known(int)>) -> (kgen.none )> !26;
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block35v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block36v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block37v1():
            r5_v29 = kgen.call () [] [callee: kgen.func_symbol <"note", [] : kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (kgen.none )> !27;
            lit.try_yield () [] []: <() -> ()>
        };
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?]], [builtin_given_names = builtin.given_names [r7]]
!2 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r8]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!11 = @[fused[?]], [builtin_given_names = builtin.given_names [r6]]
!12 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r7]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!14 = @[name: "r", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r9]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!17 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r2, r1]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!20 = @[fused[?]], [builtin_given_names = builtin.given_names [r0]]
!21 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r1]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!23 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!24 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!25 = @[fused[?, ?, ?]], [builtin_given_names = builtin.given_names [r2, r1]]
!26 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!27 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
