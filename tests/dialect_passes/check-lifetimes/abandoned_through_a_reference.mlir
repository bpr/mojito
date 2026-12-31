builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier L, mojito_symbol: builtin.string "L", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Deinitable", "Movable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "close it", mojito_struct_decl: mojito.struct_decl <"abandoned_through_a_reference", [[Bool(false)], [Bool(true)]], [], [<"close", false>], true, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "n", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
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
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[]>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier binding, mojito_symbol: builtin.string "binding", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"L" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"L" []>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Mut, OwnedInMem], <false, false>, <2, Default>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"a", false>, <"b", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(s0_v0: lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        s2_v2 = lit.var_decl () [] [mojito_var: mojito.var <"r", true>]: <() -> (lit.ref <lit.ref <lit.struct <"L" []>, mojito.local_origin <371> : lit.origin <Known(true)>, Known(0)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v3 = mojito.ref_make (s0_v0) [] [mojito_place: mojito.place <Some(lit.struct <"L" []>), Some(lit.struct <"L" []>), Absent>]: <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"L" []>, mojito.local_origin <371> : lit.origin <Known(true)>, Known(0)>)> !2;
        lit.ref_store (r0_v3, s2_v2) [] [mojito_var_store: mojito.var_store <Some(lit.ref <lit.struct <"L" []>, mojito.local_origin <371> : lit.origin <Known(true)>, Known(0)>), false>]: <(lit.ref <lit.struct <"L" []>, mojito.local_origin <371> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.ref <lit.struct <"L" []>, mojito.local_origin <371> : lit.origin <Known(true)>, Known(0)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !3;
        r1_v4 = mojito.loans_establish (s2_v2, s0_v0) [] [mojito_loans: mojito.loans <[<true, false, true, Some(lit.struct <"L" []>), Some(lit.struct <"L" []>), Absent, Absent>]>]: <(lit.ref <lit.ref <lit.struct <"L" []>, mojito.local_origin <371> : lit.origin <Known(true)>, Known(0)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !4;
        r2_v5 = lit.load_consume (s1_v1) [] [mojito_var_use: mojito.var_use <Move, Absent>]: <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"L" []>)> !5;
        r3_v6 = mojito.interiors_invalidate (s0_v0, s2_v2) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.ref <lit.struct <"L" []>, mojito.local_origin <371> : lit.origin <Known(true)>, Known(0)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !6;
        lit.ref_store (r2_v5, s0_v0) [] [mojito_place: mojito.place <Some(lit.struct <"L" []>), Some(lit.struct <"L" []>), Some(2)>]: <(lit.struct <"L" []>, lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !7;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1]]
!1 = [builtin_given_names = builtin.given_names [s2]]
!2 = @[fused[fused<mojito.span <357, 366, Absent>>["abandoned_through_a_reference.mojo": line: 15, column: 5], fused<mojito.span <357, 366, Some(0)>>["abandoned_through_a_reference.mojo": line: 15, column: 5]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <357, 366, Absent>>["abandoned_through_a_reference.mojo": line: 15, column: 5]]], []
!4 = @[fused[fused<mojito.span <357, 366, Absent>>["abandoned_through_a_reference.mojo": line: 15, column: 5], fused<mojito.span <357, 366, Some(0)>>["abandoned_through_a_reference.mojo": line: 15, column: 5]]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[fused<mojito.span <375, 377, Absent>>["abandoned_through_a_reference.mojo": line: 16, column: 9], fused<mojito.span <375, 377, Some(1)>>["abandoned_through_a_reference.mojo": line: 16, column: 9]]], [builtin_given_names = builtin.given_names [r2]]
!6 = @[fused[fused<mojito.span <375, 377, Absent>>["abandoned_through_a_reference.mojo": line: 16, column: 9], fused<mojito.span <375, 377, Some(0)>>["abandoned_through_a_reference.mojo": line: 16, column: 9]]], [builtin_given_names = builtin.given_names [r3]]
!7 = @[fused[fused<mojito.span <375, 377, Absent>>["abandoned_through_a_reference.mojo": line: 16, column: 9]]], []
