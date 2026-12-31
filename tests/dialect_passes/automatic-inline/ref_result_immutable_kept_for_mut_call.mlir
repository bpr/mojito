builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Counter, mojito_symbol: builtin.string "Counter", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "n", type: builtin.type lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>]: <() -> ()>;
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
    kgen.func () [] [builtin_sym_name: builtin.identifier Counter___init__, mojito_symbol: builtin.string "Counter.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Counter" []>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r2_v0: kgen.pointer <lit.struct <"Counter" []>, Known(0)>) !0:
        r1_v1 = kgen.param_constant () [] [value: kgen.simd <0 : lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>>]: <() -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !1;
        r3_v2 = kgen.struct_gep (r2_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>)> !2;
        pop.store (r1_v1, r3_v2) [] []: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier Counter_get, mojito_symbol: builtin.string "Counter.get", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(r1_v3: kgen.pointer <lit.struct <"Counter" []>, Known(0)>) !3:
        r2_v4 = kgen.struct_gep (r1_v3) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>)> !4;
        r0_v5 = mojito.pointer_convert (r2_v4) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !5;
        hlcf.return r0_v5
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier print, mojito_symbol: builtin.string "print", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block12v1(r0_v6: lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) !6:
        r1_v7 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>)> !7;
        pop.stack_alloc_lifetime_start (r1_v7) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>) -> ()>;
        pop.store (r0_v6, r1_v7) [] []: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block13v1():
        r14_v8 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Counter" []>, Known(0)>)> !8;
        r15_v9 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>)> !9;
        r16_v10 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>)> !10;
        r21_v11 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Counter" []>, Known(0)>)> !11;
        pop.stack_alloc_lifetime_start (r21_v11) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> ()>;
        r22_v12 = kgen.call (r21_v11) [] [callee: kgen.func_symbol <"Counter.__init__", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Counter" []>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (kgen.none )> !12;
        r0_v13 = pop.load (r21_v11) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (lit.struct <"Counter" []>)> !13;
        pop.stack_alloc_lifetime_end (r21_v11) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> ()>;
        pop.stack_alloc_lifetime_start (r14_v8) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> ()>;
        pop.store (r0_v13, r14_v8) [] []: <(lit.struct <"Counter" []>, kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> ()>;
        r2_v14 = kgen.param_constant () [] [value: kgen.simd <5 : lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>>]: <() -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !14;
        r4_v15 = mojito.pointer_convert (r14_v8) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (lit.ref <lit.struct <"Counter" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !15;
        r5_v16 = kgen.call (r4_v15) [] [callee: kgen.func_symbol <"Counter.get", []> : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Counter" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>)> !16;
        pop.stack_alloc_lifetime_start (r15_v9) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()>;
        pop.store (r5_v16, r15_v9) [] []: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()>;
        r17_v17 = pop.load (r15_v9) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>)> !17;
        r18_v18 = lit.ref_to_pointer (r17_v17) [] []: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>)> !18;
        pop.store (r2_v14, r18_v18) [] []: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>) -> ()>;
        pop.stack_alloc_lifetime_end (r15_v9) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()>;
        r8_v19 = mojito.pointer_convert (r14_v8) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (lit.ref <lit.struct <"Counter" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !19;
        r9_v20 = kgen.call (r8_v19) [] [callee: kgen.func_symbol <"Counter.get", []> : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Counter" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>)> !20;
        pop.stack_alloc_lifetime_start (r16_v10) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()>;
        pop.store (r9_v20, r16_v10) [] []: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()>;
        r19_v21 = pop.load (r16_v10) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>)> !21;
        r20_v22 = lit.ref_to_pointer (r19_v21) [] []: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>)> !22;
        r11_v23 = pop.load (r20_v22) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !23;
        pop.stack_alloc_lifetime_end (r16_v10) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_field <mojito.local_origin <131> : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()>;
        r13_v24 = kgen.call (r11_v23) [] [callee: kgen.func_symbol <"print", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )> !24;
        pop.stack_alloc_lifetime_end (r14_v8) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> ()>;
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!1 = @[fused[?, fused<mojito.span <77, 78, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!3 = @[fused[?]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!5 = @[fused[?, fused<mojito.span <137, 143, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!6 = @[fused[?]], [builtin_given_names = builtin.given_names [r0]]
!7 = @[name: "x", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r1]]
!8 = @[name: "c", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r14]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!11 = @[fused[?, fused<mojito.span <170, 179, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r21]]
!12 = @[fused[?, fused<mojito.span <170, 179, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r22]]
!13 = @[fused[?, fused<mojito.span <170, 179, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!14 = @[fused[?, fused<mojito.span <194, 195, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!15 = @[fused[?, fused<mojito.span <180, 185, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!16 = @[fused[?, fused<mojito.span <180, 191, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!18 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!19 = @[fused[?, fused<mojito.span <206, 207, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!20 = @[fused[?, fused<mojito.span <206, 213, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r19]]
!22 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r20]]
!23 = @[fused[?, fused<mojito.span <206, 213, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!24 = @[fused[?, fused<mojito.span <196, 214, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
