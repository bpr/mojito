builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier R, mojito_symbol: builtin.string "R", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"RegisterPassable", "ImplicitlyCopyable", "Movable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"cases", [[Bool(true)], [Bool(true)], [Bool(true)]], [], [<"consume", false>], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "n", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block3v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "R.copy"]: <() -> ()>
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
    kgen.func () [] [builtin_sym_name: builtin.identifier R_consume, mojito_symbol: builtin.string "R.consume", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"R" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[DeinitMem], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.simd <Known(1), Known(int)>)>, <[DeinitMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r0_v0: lit.struct <"R" []>) !0:
        r1_v1 = mojito.field_get (r0_v0) [] [field: builtin.string "n"]: <(lit.struct <"R" []>) -> (kgen.simd <Known(1), Known(int)>)> !1;
        hlcf.return r1_v1
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier taken, mojito_symbol: builtin.string "taken", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"R" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[OwnedInMem], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"R" []>) -> (kgen.simd <Known(1), Known(int)>)>, <[OwnedInMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"r", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(r2_v2: lit.struct <"R" []>) !2:
        r3_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"R" []>, Known(0)>)> !3;
        pop.stack_alloc_lifetime_start (r3_v3) [] []: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> ()>;
        pop.store (r2_v2, r3_v3) [] []: <(lit.struct <"R" []>, kgen.pointer <lit.struct <"R" []>, Known(0)>) -> ()>;
        r0_v4 = mojito.pointer_convert (r3_v3) [] []: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> (lit.ref <lit.struct <"R" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !4;
        r1_v5 = kgen.call (r0_v4) [] [callee: kgen.func_symbol <"R.consume", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.simd <Known(1), Known(int)>)>, <[DeinitMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"R" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        pop.stack_alloc_lifetime_end (r3_v3) [] []: <(kgen.pointer <lit.struct <"R" []>, Known(0)>) -> ()>;
        hlcf.return r1_v5
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!3 = @[name: "r", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r3]]
!4 = @[fused[?, fused<mojito.span <548, 549, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[?, fused<mojito.span <548, 560, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
