builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD_mono_VDType_2eint_VSIMDLength_281_29, mojito_symbol: builtin.string "SIMD$mono$VDType$2eint$VSIMDLength$281$29", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Absable", "Boolable", "__module$std$math$math$Ceilable", "__module$std$math$math$CeilDivable", "Comparable", "Defaultable", "__module$std$math$math$DivModable", "Equatable", "__module$std$math$math$Floorable", "Hashable", "Indexer", "Intable", "Roundable", "Sized", "TrivialRegisterPassable", "__module$std$math$math$Truncable", "Writable", "__module$std$builtin$int$_FromInt">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [<"__abs__", "SIMD.__abs__$mono$VDType$2eint$VSIMDLength$281$29">, <"__getitem__", "SIMD.__getitem__$mono$VDType$2eint$VSIMDLength$281$29">, <"__mlir_index__", "SIMD.__mlir_index__$mono$VDType$2eint$VSIMDLength$281$29">, <"write_to$ov$Some$u5B$Writer$u5D$$Writer", "SIMD.write_to$ov$Some$u5B$Writer$u5D$$Writer$mono$H96747531c94ce42bf6b940990b00c46c">], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Known(1), Known(int)>]: <() -> ()>;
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
    kgen.func () [] [builtin_sym_name: builtin.identifier SIMD_copy_mono_VDType_2eint_VSIMDLength_281_29, mojito_symbol: builtin.string "SIMD.copy$mono$VDType$2eint$VSIMDLength$281$29", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r0_v0: kgen.simd <Known(1), Known(int)>) !0:
        hlcf.return r0_v0
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier take_mono_TInt, mojito_symbol: builtin.string "take$mono$TInt", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(r2_v1: kgen.simd <Known(1), Known(int)>) !1:
        r3_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !2;
        pop.store (r2_v1, r3_v2) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r0_v3 = mojito.pointer_convert (r3_v2) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !3;
        r1_v4 = kgen.call (r0_v3) [] [callee: kgen.func_symbol <"SIMD.copy$mono$VDType$2eint$VSIMDLength$281$29", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
        hlcf.return r1_v4
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier forward_mono_TInt, mojito_symbol: builtin.string "forward$mono$TInt", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block12v1(r2_v5: kgen.simd <Known(1), Known(int)>) !5:
        r3_v6 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>)> !6;
        pop.store (r2_v5, r3_v6) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()>;
        r0_v7 = mojito.pointer_convert (r3_v6) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !7;
        r1_v8 = kgen.call (r0_v7) [] [callee: kgen.func_symbol <"take$mono$TInt", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !8;
        hlcf.return r1_v8
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!2 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r3]]
!3 = @[fused[?, fused<mojito.span <56, 57, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[?, fused<mojito.span <56, 64, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!6 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r3]]
!7 = @[fused[?, fused<mojito.span <131, 132, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!8 = @[fused[?, fused<mojito.span <126, 133, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
