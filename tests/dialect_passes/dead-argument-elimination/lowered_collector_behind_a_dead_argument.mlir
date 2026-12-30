builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Negative, mojito_symbol: builtin.string "Negative", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"cases", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "x", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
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
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, lit.struct <"VariadicList" [Ty(kgen.simd <Known(1), Known(int)>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <true, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, lit.struct <"Negative" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"dead", PosOrKw, NotVararg, Absent>, <"", PosOrKw, PosVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Some(2), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r0_v0: kgen.simd <Known(1), Known(int)>, r1_v1: lit.struct <"VariadicList" [Ty(kgen.simd <Known(1), Known(int)>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>) !0:
        r2_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Negative" []>, Known(0)>)> !1;
        r4_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"VariadicList" [Ty(kgen.simd <Known(1), Known(int)>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, Known(0)>)> !2;
        pop.store (r1_v1, r4_v3) [] []: <(lit.struct <"VariadicList" [Ty(kgen.simd <Known(1), Known(int)>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, kgen.pointer <lit.struct <"VariadicList" [Ty(kgen.simd <Known(1), Known(int)>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, Known(0)>) -> ()>;
        r3_v4 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !3;
        hlcf.return r3_v4
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <true, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Negative" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Some(2), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1():
        r0_v5 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !4;
        r1_v6 = kgen.param_constant () [] [value: interp.uninitmem <lit.struct <"VariadicList" [Ty(kgen.simd <Known(1), Known(int)>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>>]: <() -> (lit.struct <"VariadicList" [Ty(kgen.simd <Known(1), Known(int)>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>)> !5;
        r2_v7 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Negative" []>, Known(0)>)> !6;
        r4_v8, r3_v9 = kgen.call (r0_v5, r1_v6, r2_v7) [] [callee: kgen.func_symbol <"f", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>, lit.struct <"Negative" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"dead", PosOrKw, NotVararg, Absent>, <"", PosOrKw, PosVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Some(1), []>]: <(kgen.simd <Known(1), Known(int)>, lit.struct <"VariadicList" [Ty(kgen.simd <Known(1), Known(int)>), Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>)]>, kgen.pointer <lit.struct <"Negative" []>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.simd <Known(1), Known(int)>)> !7;
        hlcf.if (r4_v8) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block12v1():
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block13v1():
            hlcf.yield () [] []: <() -> ()>
        };
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier __toplevel__, mojito_symbol: builtin.string "__toplevel__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_body: mojito.body <Absent, [], [], [], []>]: <() -> ()>
    {
      ^block14v1():
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <0, 5, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <10, 15, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0, r1]]
!1 = @[name: "error", loc: (fused[?, fused<mojito.span <20, 25, Absent>>["cases.mojo": line: 0, column: 0]])], [builtin_given_names = builtin.given_names [r2]]
!2 = @[name: "rest", loc: (fused[?, fused<mojito.span <40, 45, Absent>>["cases.mojo": line: 0, column: 0]])], [builtin_given_names = builtin.given_names [r4]]
!3 = @[fused[?, fused<mojito.span <30, 35, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!4 = @[fused[?, fused<mojito.span <0, 5, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[?, fused<mojito.span <10, 15, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!6 = @[name: "error", loc: (fused[?, fused<mojito.span <20, 25, Absent>>["cases.mojo": line: 0, column: 0]])], [builtin_given_names = builtin.given_names [r2]]
!7 = @[fused[?, fused<mojito.span <40, 45, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <30, 35, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4, r3]]
