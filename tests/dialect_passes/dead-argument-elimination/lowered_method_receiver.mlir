builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Box, mojito_symbol: builtin.string "Box", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"cases", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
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
    kgen.func () [] [builtin_sym_name: builtin.identifier Box_get, mojito_symbol: builtin.string "Box.get", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Box" []>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>, <"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r0_v0: kgen.pointer <lit.struct <"Box" []>, Known(0)>, r1_v1: kgen.simd <Known(1), Known(int)>) !0:
        hlcf.return r1_v1
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1():
        r0_v2 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(7))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !1;
        r3_v3 = kgen.struct_create (r0_v2) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Box" []>)> !2;
        r1_v4 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Box" []>, Known(0)>)> !3;
        pop.store (r3_v3, r1_v4) [] []: <(lit.struct <"Box" []>, kgen.pointer <lit.struct <"Box" []>, Known(0)>) -> ()>;
        r2_v5 = kgen.call (r1_v4, r0_v2) [] [callee: kgen.func_symbol <"Box.get", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>, <"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.pointer <lit.struct <"Box" []>, Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier __toplevel__, mojito_symbol: builtin.string "__toplevel__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_body: mojito.body <Absent, [], [], [], []>]: <() -> ()>
    {
      ^block12v1():
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <0, 5, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <10, 15, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0, r1]]
!1 = @[fused[?, fused<mojito.span <0, 5, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, fused<mojito.span <30, 35, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!3 = @[name: "box", loc: (fused[?, fused<mojito.span <10, 15, Absent>>["cases.mojo": line: 0, column: 0]])], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, fused<mojito.span <20, 25, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
