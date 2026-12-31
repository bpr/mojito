builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier P, mojito_symbol: builtin.string "P", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "x", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type kgen.simd <Known(4), Known(float32)>]: <() -> ()>;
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
    kgen.func () [] [builtin_sym_name: builtin.identifier read_in_region, mojito_symbol: builtin.string "read_in_region", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"P" []>, lit.struct <"Bool" []>) -> (kgen.simd <Known(4), Known(float32)>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"P" []>, lit.struct <"Bool" []>) -> (kgen.simd <Known(4), Known(float32)>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"p", PosOrKw, NotVararg, Absent>, <"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r0_v0: lit.struct <"P" []>, r8_v1: lit.struct <"Bool" []>) !0:
        r1_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"P" []>, Known(0)>)> !1;
        pop.store (r0_v0, r1_v2) [] []: <(lit.struct <"P" []>, kgen.pointer <lit.struct <"P" []>, Known(0)>) -> ()>;
        r2_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"P" []>, Known(0)>)> !2;
        r3_v4 = pop.load (r1_v2) [] []: <(kgen.pointer <lit.struct <"P" []>, Known(0)>) -> (lit.struct <"P" []>)> !3;
        pop.store (r3_v4, r2_v3) [] []: <(lit.struct <"P" []>, kgen.pointer <lit.struct <"P" []>, Known(0)>) -> ()>;
        hlcf.if (r8_v1) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block11v1():
            r4_v7 = kgen.struct_gep (r2_v3) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"P" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>)> !4;
            r5_v8 = pop.load (r4_v7) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> (kgen.simd <Known(4), Known(float32)>)> !5;
            hlcf.return r5_v8
        }
        
        {
          ^block12v1():
            hlcf.yield () [] []: <() -> ()>
        };
        r6_v5 = kgen.struct_gep (r1_v2) [] [index: builtin.integer <1: i64>]: <(kgen.pointer <lit.struct <"P" []>, Known(0)>) -> (kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>)> !6;
        r7_v6 = pop.load (r6_v5) [] []: <(kgen.pointer <kgen.simd <Known(4), Known(float32)>, Known(0)>) -> (kgen.simd <Known(4), Known(float32)>)> !7;
        hlcf.return r7_v6
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0, r8]]
!1 = @[name: "a", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r1]]
!2 = @[name: "b", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r2]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
