builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Box, mojito_symbol: builtin.string "Box", params: builtin.type kgen.generator <[lit.trait <"ImplicitlyCopyable", "Deinitable">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Box", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"ctor", [[Bool(true)]], [<"__deinit__", "Box.__deinit__">, <"__moveinit__", "Box.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>]: <() -> ()>;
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Bool(true), Trivial<Movable, Type(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)>>]>]: <() -> ()>
        {
          ^block7v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Bool(true), Trivial<Deinitable, Type(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)>>]>]: <() -> ()>
        {
          ^block8v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Box___init__, mojito_symbol: builtin.string "Box.__init__", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"ImplicitlyCopyable", "Deinitable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Box" [Ty(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <1, Default>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Box", 0, Absent, Absent>]>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>, kgen.pointer <lit.struct <"Box" [Ty(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block9v1(r2_v0: kgen.pointer <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>, r1_v1: kgen.pointer <lit.struct <"Box" [Ty(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>, Known(0)>) !0:
        r3_v2 = mojito.pointer_convert (r2_v0) [] []: <(kgen.pointer <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !1;
        r4_v3 = pop.load (r3_v2) [] []: <(lit.ref <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)> !2;
        r0_v4 = mojito.value_copy (r4_v3) [] []: <(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>) -> (kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)> !3;
        r5_v5 = kgen.struct_gep (r1_v1) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Box" [Ty(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>, Known(0)>) -> (kgen.pointer <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>)> !4;
        pop.store (r0_v4, r5_v5) [] []: <(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, kgen.pointer <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Box___deinit__, mojito_symbol: builtin.string "Box.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Box" [Ty(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r0_v6: kgen.pointer <lit.struct <"Box" [Ty(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>, Known(0)>) !5:
        r1_v7 = kgen.struct_gep (r0_v6) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Box" [Ty(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>, Known(0)>) -> (kgen.pointer <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>)> !6;
        r2_v8 = mojito.pointer_convert (r1_v7) [] []: <(kgen.pointer <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !7;
        r4_v9 = kgen.call_param (r2_v8) [] [callee: kgen.get_witness <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, "Deinitable", "__trait_dispatch.__deinit__$ov$" : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !8;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier constructor, mojito_symbol: builtin.string "constructor", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(r6_v10: lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) !9:
        r7_v11 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !10;
        pop.store (r6_v10, r7_v11) [] []: <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r8_v12 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Known(0)>)> !11;
        r0_v13 = mojito.pointer_convert (r7_v11) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !12;
        r10_v14 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Known(0)>)> !13;
        pop.stack_alloc_lifetime_start (r10_v14) [] []: <(kgen.pointer <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Known(0)>) -> ()>;
        r11_v15 = kgen.call (r0_v13, r10_v14) [] [callee: kgen.func_symbol <"Box.__init__", [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)] : kgen.generator <[lit.trait <"ImplicitlyCopyable", "Deinitable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Box" [Ty(kgen.param <Binder<<"Box", 0, "T"> ["ImplicitlyCopyable", "Deinitable"]; ; >>)]>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <1, Default>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Box", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, [<Some("T"), false, Absent>]>]: <(lit.ref <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, kgen.pointer <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Known(0)>) -> (kgen.none )> !14;
        r1_v16 = pop.load (r10_v14) [] []: <(kgen.pointer <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Known(0)>) -> (lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>)> !15;
        pop.stack_alloc_lifetime_end (r10_v14) [] []: <(kgen.pointer <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Known(0)>) -> ()>;
        pop.store (r1_v16, r8_v12) [] []: <(lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, kgen.pointer <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Known(0)>) -> ()>;
        r9_v17 = kgen.struct_gep (r8_v12) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !16;
        r2_v18 = pop.load (r9_v17) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !17;
        r4_v19 = mojito.pointer_convert (r8_v12) [] []: <(kgen.pointer <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Known(0)>) -> (lit.ref <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !18;
        r5_v20 = kgen.call (r4_v19) [] [callee: kgen.func_symbol <"Box.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !19;
        r3_v21 = mojito.value_copy (r2_v18) [] []: <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !20;
        hlcf.return r3_v21
    }
}

outlined_attributes:
!0 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2, r1]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!3 = @[fused[?, fused<mojito.span <162, 163, Absent>>["ctor.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!5 = @[fused[?]], [builtin_given_names = builtin.given_names [r0]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!9 = @[fused[?]], [builtin_given_names = builtin.given_names [r6]]
!10 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r7]]
!11 = @[name: "b", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r8]]
!12 = @[fused[?, fused<mojito.span <219, 220, Absent>>["ctor.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!13 = @[fused[?, fused<mojito.span <210, 221, Absent>>["ctor.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!14 = @[fused[?, fused<mojito.span <210, 221, Absent>>["ctor.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!15 = @[fused[?, fused<mojito.span <210, 221, Absent>>["ctor.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!17 = @[fused[?, fused<mojito.span <233, 236, Absent>>["ctor.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!18 = @[fused[?, fused<mojito.span <233, 236, Absent>>["ctor.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!19 = @[fused[?, fused<mojito.span <233, 236, Absent>>["ctor.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!20 = @[fused[?, fused<mojito.span <233, 236, Absent>>["ctor.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
