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
    kgen.func () [] [builtin_sym_name: builtin.identifier entry_overdefined, mojito_symbol: builtin.string "entry_overdefined", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>, <"e", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r0_v0: lit.struct <"Bool" []>, r7_v1: kgen.simd <Known(1), Known(int)>) !0:
        r1_v2 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !1;
        r6_v3 = hlcf.loop (r1_v2) [] []: <(kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)>
        {
          ^block11v1(r2_v4: kgen.simd <Known(1), Known(int)>) !2:
            r3_v5 = kgen.param_constant () [] [value: mojito.param <kgen.simd <Known(1), Known(int)> | Constant(Int(3))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !3;
            r4_v6 = pop.add (r2_v4, r7_v1) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !4;
            r5_v7 = pop.add (r2_v4, r3_v5) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !5;
            hlcf.if (r0_v0) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block12v1():
                hlcf.continue (r4_v6) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
            }
            
            {
              ^block13v1():
                hlcf.yield () [] []: <() -> ()>
            };
            hlcf.break (r5_v7) [] []: <(kgen.simd <Known(1), Known(int)>) -> ()>
        } !6;
        hlcf.return r6_v3
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0, r7]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
