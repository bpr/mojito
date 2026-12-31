builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier D, mojito_symbol: builtin.string "D", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [<"__deinit__", "D.__deinit__">], [], false, [], [], []>]: <() -> ()>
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
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier P, mojito_symbol: builtin.string "P", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [<"__deinit__", "P.__deinit__">], [], false, [], [], []>]: <() -> ()>
    {
      ^block10v1():
        lit.struct_field () [] [name: builtin.string "a", type: builtin.type lit.struct <"D" []>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "b", type: builtin.type lit.struct <"D" []>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "c", type: builtin.type lit.struct <"D" []>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block11v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block12v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block13v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block14v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block15v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block16v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block17v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block18v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block19v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block20v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block21v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block22v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block23v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block24v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block25v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier P___init__, mojito_symbol: builtin.string "P.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"Error" []>, lit.struct <"P" []>) -> (kgen.none )>, <[Unspelled, ByrefError, ByrefResult], <true, false>, <0, Default>>, <[<"mode", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"P" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"mode", false>, <"self", false>]>, mojito_body: mojito.body <Var(2), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block26v1(v0: lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, v1: lit.ref <lit.struct <"P" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>):
        v2 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        r0_v3 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]> | Constant(IntLiteral("2"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>)> !0;
        r23_v4 = mojito.literal_materialize (r0_v3) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("2"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !1;
        r1_v5 = kgen.struct_create (r23_v4) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !2;
        r2_v6 = kgen.call (r1_v5) [] [callee: kgen.func_symbol <"D.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"D" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"D" []>)> !3;
        v7 = lit.ref_struct_ger (v1) [] [field: builtin.string "b"]: <(lit.ref <lit.struct <"P" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"D" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        lit.ref_store (r2_v6, v7) [] [mojito_place: mojito.place <Some(lit.struct <"P" []>), Some(lit.struct <"D" []>), Absent>]: <(lit.struct <"D" []>, lit.ref <lit.struct <"D" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r3_v8 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !4;
        r24_v9 = mojito.literal_materialize (r3_v8) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r4_v10 = kgen.struct_create (r24_v9) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !6;
        r5_v11 = kgen.call (r4_v10) [] [callee: kgen.func_symbol <"D.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"D" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"D" []>)> !7;
        v12 = lit.ref_struct_ger (v1) [] [field: builtin.string "a"]: <(lit.ref <lit.struct <"P" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"D" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        lit.ref_store (r5_v11, v12) [] [mojito_place: mojito.place <Some(lit.struct <"P" []>), Some(lit.struct <"D" []>), Absent>]: <(lit.struct <"D" []>, lit.ref <lit.struct <"D" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r8_v13 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]> | Constant(IntLiteral("0"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>)> !8;
        r25_v14 = mojito.literal_materialize (r8_v13) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("0"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        r9_v15 = kgen.struct_create (r25_v14) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !10;
        r7_v16 = lit.ref_load (v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !11;
        r10_v17 = kgen.call (r7_v16, r9_v15) [] [callee: kgen.func_symbol <"int_eq", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"Bool" []>)> !12;
        hlcf.if (r10_v17) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block27v1():
            r11_v28 = kgen.param_constant () [] [value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]> | Constant(Str("x"))>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>)> !13;
            r12_v29 = kgen.call (r11_v28) [] [callee: kgen.func_symbol <"Error", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>) -> (lit.struct <"Error" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>) -> (lit.struct <"Error" []>)> !14;
            lit.ref_store (r12_v29, v2) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Error" []>), false>]: <(lit.struct <"Error" []>, lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block28v1():
            hlcf.yield () [] []: <() -> ()>
        };
        r13_v18 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !15;
        r26_v19 = mojito.literal_materialize (r13_v18) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("3"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !16;
        r14_v20 = kgen.struct_create (r26_v19) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !17;
        r15_v21 = kgen.call (r14_v20) [] [callee: kgen.func_symbol <"D.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"D" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"D" []>)> !18;
        v22 = lit.ref_struct_ger (v1) [] [field: builtin.string "c"]: <(lit.ref <lit.struct <"P" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"D" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        lit.ref_store (r15_v21, v22) [] [mojito_place: mojito.place <Some(lit.struct <"P" []>), Some(lit.struct <"D" []>), Absent>]: <(lit.struct <"D" []>, lit.ref <lit.struct <"D" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r18_v23 = kgen.param_constant () [] [value: mojito.param <lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]> | Constant(IntLiteral("1"))>]: <() -> (lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>)> !19;
        r27_v24 = mojito.literal_materialize (r18_v23) [] []: <(lit.struct <"IntLiteral" [Val(mojito.param <pop.int_literal  | Constant(PopIntLiteral("1"))>)]>) -> (kgen.simd <Known(1), Known(int)>)> !20;
        r19_v25 = kgen.struct_create (r27_v24) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !21;
        r17_v26 = lit.ref_load (v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !22;
        r20_v27 = kgen.call (r17_v26, r19_v25) [] [callee: kgen.func_symbol <"int_eq", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"Bool" []>)> !23;
        hlcf.if (r20_v27) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block29v1():
            r21_v30 = kgen.param_constant () [] [value: mojito.param <lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]> | Constant(Str("x"))>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>)> !24;
            r22_v31 = kgen.call (r21_v30) [] [callee: kgen.func_symbol <"Error", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>) -> (lit.struct <"Error" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>) -> (lit.struct <"Error" []>)> !25;
            lit.ref_store (r22_v31, v2) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Error" []>), false>]: <(lit.struct <"Error" []>, lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block30v1():
            hlcf.yield () [] []: <() -> ()>
        };
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier D___deinit__, mojito_symbol: builtin.string "D.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier D___init__, mojito_symbol: builtin.string "D.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"D" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"D" []>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier P___deinit__, mojito_symbol: builtin.string "P.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <true, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier note, mojito_symbol: builtin.string "note", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Error, mojito_symbol: builtin.string "Error", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>) -> (lit.struct <"Error" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(mojito.param <kgen.string  | Constant(KgenString("x"))>)]>) -> (lit.struct <"Error" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier int_eq, mojito_symbol: builtin.string "int_eq", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>) -> (lit.struct <"Bool" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?, fused<mojito.span <300, 301, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?, fused<mojito.span <300, 301, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r23]]
!2 = @[fused[?, fused<mojito.span <300, 301, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, fused<mojito.span <298, 302, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, fused<mojito.span <322, 323, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!5 = @[fused[?, fused<mojito.span <322, 323, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r24]]
!6 = @[fused[?, fused<mojito.span <322, 323, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!7 = @[fused[?, fused<mojito.span <320, 324, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!8 = @[fused[?, fused<mojito.span <344, 345, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!9 = @[fused[?, fused<mojito.span <344, 345, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r25]]
!10 = @[fused[?, fused<mojito.span <344, 345, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!11 = @[fused[?, fused<mojito.span <336, 340, Some(0)>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!12 = @[fused[?, fused<mojito.span <336, 345, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!13 = @[fused[?, fused<mojito.span <371, 374, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!14 = @[fused[?, fused<mojito.span <365, 375, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!15 = @[fused[?, fused<mojito.span <395, 396, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
!16 = @[fused[?, fused<mojito.span <395, 396, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r26]]
!17 = @[fused[?, fused<mojito.span <395, 396, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
!18 = @[fused[?, fused<mojito.span <393, 397, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r15]]
!19 = @[fused[?, fused<mojito.span <417, 418, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r18]]
!20 = @[fused[?, fused<mojito.span <417, 418, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r27]]
!21 = @[fused[?, fused<mojito.span <417, 418, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r19]]
!22 = @[fused[?, fused<mojito.span <409, 413, Some(0)>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!23 = @[fused[?, fused<mojito.span <409, 418, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r20]]
!24 = @[fused[?, fused<mojito.span <444, 447, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r21]]
!25 = @[fused[?, fused<mojito.span <438, 448, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r22]]
