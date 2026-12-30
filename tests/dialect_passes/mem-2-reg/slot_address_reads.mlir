builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block3v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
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
    kgen.func () [] [builtin_sym_name: builtin.identifier address_copied, mojito_symbol: builtin.string "address_copied", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r4_v0: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) !0:
        r5_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !1;
        pop.stack_alloc_lifetime_start (r5_v1) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r4_v0, r5_v1) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r6_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !2;
        r0_v3 = pop.load (r5_v1) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !3;
        pop.stack_alloc_lifetime_start (r6_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r0_v3, r6_v2) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r1_v4 = mojito.pointer_convert (r6_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !4;
        r3_v5 = pop.load (r1_v4) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !5;
        pop.stack_alloc_lifetime_end (r6_v2) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        hlcf.return r3_v5
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier addressed, mojito_symbol: builtin.string "addressed", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(r9_v6: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) !6:
        r10_v7 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !7;
        pop.stack_alloc_lifetime_start (r10_v7) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r9_v6, r10_v7) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r11_v8 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !8;
        r0_v9 = pop.load (r10_v7) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !9;
        pop.stack_alloc_lifetime_start (r11_v8) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        pop.store (r0_v9, r11_v8) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r1_v10 = mojito.pointer_convert (r11_v8) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !10;
        r2_v11 = pop.load (r1_v10) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !11;
        r3_v12 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(1))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !12;
        r6_v13 = mojito.field_get (r2_v11) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !13;
        r7_v14 = mojito.field_get (r3_v12) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !14;
        r8_v15 = pop.add (r6_v13, r7_v14) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !15;
        r4_v16 = kgen.struct_create (r8_v15) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !16;
        pop.store (r4_v16, r1_v10) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r5_v17 = pop.load (r1_v10) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !17;
        pop.stack_alloc_lifetime_end (r11_v8) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        hlcf.return r5_v17
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r4]]
!1 = @[name: "a", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r5]]
!2 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r6]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!6 = @[fused[?]], [builtin_given_names = builtin.given_names [r9]]
!7 = @[name: "a", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r10]]
!8 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r11]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
