builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier L, mojito_symbol: builtin.string "L", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Deinitable", "Movable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "close it", mojito_struct_decl: mojito.struct_decl <"abandoned_through_a_pointer", [[Bool(false)], [Bool(true)]], [], [<"close", false>], true, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "n", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>;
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
    kgen.generator () [] [builtin_sym_name: builtin.identifier pointee, mojito_symbol: builtin.string "pointee", funcTypeGenerator: builtin.type kgen.generator <[lit.origin <Known(true)>, lit.origin <Known(true)>], kgen.func <builtin.function <(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"L" []>), Origin<kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>, lit.ref <lit.struct <"L" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, OwnedInMem], <false, false>, <1, Default>>, <[<"p", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[<"$$_mlir_origin_origin_p", Inferred, NotVararg, Absent>, <"$origin_p", Inferred, NotVararg, Absent>] {}>, [Origin<"pointee", 0, true, Absent>, Origin<"pointee", 1, false, Some(<"pointee", 0, "$$_mlir_origin_origin_p">)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"L" []>), Origin<kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"p", false>, <"b", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(s0_v0: lit.ref <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"L" []>), Origin<kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v2 = lit.ref_load (s0_v0) [] [mojito_place: mojito.place <Some(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"L" []>), Origin<kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>), Some(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"L" []>), Origin<kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>), Absent>]: <(lit.ref <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"L" []>), Origin<kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"L" []>), Origin<kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>)> !1;
        r2_v3 = kgen.call (r0_v2) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, kgen.param_decl_ref <"Pointer", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>)>, <[Unspelled], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"L" []>), Origin<kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>) -> (lit.ref <lit.struct <"L" []>, kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>, Known(0)>)> !2;
        r3_v4 = lit.load_consume (s1_v1) [] [mojito_var_use: mojito.var_use <Move, Absent>]: <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"L" []>)> !3;
        r4_v5 = mojito.interiors_invalidate (s0_v0) [] [mojito_invalidate: mojito.invalidate <[AnyIndex], false>]: <(lit.ref <lit.struct <"Pointer" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"L" []>), Origin<kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>>, Val(mojito.param <lit.struct <"AddressSpace" []> | Constant(Struct<"AddressSpace" ["_value": mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <0: index>]>)>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !4;
        r5_v6 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !5;
        r6_v7 = mojito.pointer_destroy (r2_v3, r5_v6) [] [mojito_element: builtin.type lit.struct <"L" []>]: <(lit.ref <lit.struct <"L" []>, kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>, Known(0)>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.none )> !6;
        lit.ref_store (r3_v4, r2_v3) [] []: <(lit.struct <"L" []>, lit.ref <lit.struct <"L" []>, kgen.param_decl_ref <"pointee", 1, "$origin_p"> : lit.origin <Known(true)>, Known(0)>) -> ()> !7;
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Pointer___getitem___ov_, mojito_symbol: builtin.string "Pointer.__getitem__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, kgen.param_decl_ref <"Pointer", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>)>, <[Unspelled], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (lit.ref <kgen.param <Binder<<"Pointer", 1, "T"> ["AnyType"]; ; >>, kgen.param_decl_ref <"Pointer", 2, "origin"> : lit.origin <Expr(kgen.param_decl_ref <"Pointer", 0, "mut"> : lit.struct <"Bool" []>)>, Expr(kgen.param_decl_ref <"Pointer", 3, "address_space"> : lit.struct <"AddressSpace" []>)>)>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1]]
!1 = @[fused[fused<mojito.span <361, 362, Absent>>["abandoned_through_a_pointer.mojo": line: 15, column: 5], fused<mojito.span <361, 362, Some(0)>>["abandoned_through_a_pointer.mojo": line: 15, column: 5]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <361, 364, Absent>>["abandoned_through_a_pointer.mojo": line: 15, column: 6], fused<mojito.span <361, 364, Absent>>["abandoned_through_a_pointer.mojo": line: 15, column: 6]]], [builtin_given_names = builtin.given_names [r2]]
!3 = @[fused[fused<mojito.span <367, 369, Absent>>["abandoned_through_a_pointer.mojo": line: 15, column: 11], fused<mojito.span <367, 369, Some(1)>>["abandoned_through_a_pointer.mojo": line: 15, column: 11]]], [builtin_given_names = builtin.given_names [r3]]
!4 = @[fused[fused<mojito.span <361, 364, Absent>>["abandoned_through_a_pointer.mojo": line: 15, column: 6], fused<mojito.span <361, 364, Some(0)>>["abandoned_through_a_pointer.mojo": line: 15, column: 6]]], [builtin_given_names = builtin.given_names [r4]]
!5 = @[fused[fused<mojito.span <361, 364, Absent>>["abandoned_through_a_pointer.mojo": line: 15, column: 6], fused<mojito.span <361, 364, Absent>>["abandoned_through_a_pointer.mojo": line: 15, column: 6]]], [builtin_given_names = builtin.given_names [r5]]
!6 = @[fused[fused<mojito.span <361, 364, Absent>>["abandoned_through_a_pointer.mojo": line: 15, column: 6], fused<mojito.span <361, 364, Absent>>["abandoned_through_a_pointer.mojo": line: 15, column: 6]]], [builtin_given_names = builtin.given_names [r6]]
!7 = @[fused[fused<mojito.span <361, 369, Absent>>["abandoned_through_a_pointer.mojo": line: 15, column: 5]]], []
