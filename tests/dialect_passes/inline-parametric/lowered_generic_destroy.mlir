builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier S, mojito_symbol: builtin.string "S", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [<"__deinit__", "S.__deinit__">], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier take, mojito_symbol: builtin.string "take", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Movable", "Deinitable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"take", 0, "T"> ["Movable", "Deinitable"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"take", 0, Absent, Absent>]>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"take", 0, "T"> ["Movable", "Deinitable"]; ; >>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r1_v0: kgen.pointer <kgen.param <Binder<<"take", 0, "T"> ["Movable", "Deinitable"]; ; >>, Known(0)>) !0:
        r2_v1 = mojito.pointer_convert (r1_v0) [] []: <(kgen.pointer <kgen.param <Binder<<"take", 0, "T"> ["Movable", "Deinitable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"take", 0, "T"> ["Movable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        r4_v2 = kgen.call_param (r2_v1) [] [callee: kgen.get_witness <kgen.type <kgen.param <Binder<<"take", 0, "T"> ["Movable", "Deinitable"]; ; >>> : kgen.type , "Deinitable", "__trait_dispatch.__deinit__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Binder<<"take", 0, "T"> ["Movable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !2;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier lowered_generic_destroy, mojito_symbol: builtin.string "lowered_generic_destroy", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(r4_v3: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) !3:
        r5_v4 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !4;
        pop.store (r4_v3, r5_v4) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> ()>;
        r6_v5 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"S" []>, Known(0)>)> !5;
        r0_v6 = pop.load (r5_v4) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !6;
        r7_v7 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"S" []>, Known(0)>)> !7;
        pop.stack_alloc_lifetime_start (r7_v7) [] []: <(kgen.pointer <lit.struct <"S" []>, Known(0)>) -> ()>;
        r8_v8 = kgen.call (r0_v6, r7_v7) [] [callee: kgen.func_symbol <"S.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"S" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, kgen.pointer <lit.struct <"S" []>, Known(0)>) -> (kgen.none )> !8;
        r1_v9 = pop.load (r7_v7) [] []: <(kgen.pointer <lit.struct <"S" []>, Known(0)>) -> (lit.struct <"S" []>)> !9;
        pop.stack_alloc_lifetime_end (r7_v7) [] []: <(kgen.pointer <lit.struct <"S" []>, Known(0)>) -> ()>;
        pop.store (r1_v9, r6_v5) [] []: <(lit.struct <"S" []>, kgen.pointer <lit.struct <"S" []>, Known(0)>) -> ()>;
        r2_v10 = pop.load (r6_v5) [] []: <(kgen.pointer <lit.struct <"S" []>, Known(0)>) -> (lit.struct <"S" []>)> !10;
        r3_v11 = kgen.call (r2_v10) [] [callee: kgen.func_symbol <"take", [Ty(lit.struct <"S" []>)] : kgen.generator <[lit.trait <"Movable", "Deinitable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"take", 0, "T"> ["Movable", "Deinitable"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"take", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"S" []>) -> (kgen.none )> !11;
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier S___deinit__, mojito_symbol: builtin.string "S.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier S___init__, mojito_symbol: builtin.string "S.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"S" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"S" []>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r1]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!3 = @[fused[?]], [builtin_given_names = builtin.given_names [r4]]
!4 = @[name: "v", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r5]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!6 = @[fused[?, fused<mojito.span <252, 253, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!7 = @[fused[?, fused<mojito.span <250, 254, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!8 = @[fused[?, fused<mojito.span <250, 254, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!9 = @[fused[?, fused<mojito.span <250, 254, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!10 = @[fused[?, fused<mojito.span <250, 254, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!11 = @[fused[?, fused<mojito.span <245, 255, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
