builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Res, mojito_symbol: builtin.string "Res", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [<"__deinit__", "Res.__deinit__">], [], false, [], [], []>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block10v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Expr(kgen.param_decl_ref <"SIMD", 1, "length"> : lit.struct <"SIMDLength" []>), Expr(kgen.param_decl_ref <"SIMD", 0, "dtype"> : lit.struct <"DType" []>)>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
        {
          ^block11v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true), Bool(true)]>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block15v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block16v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block17v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Res___init__, mojito_symbol: builtin.string "Res.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"Res" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"n", false>, <"self", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block18v1(v0: lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, v1: lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>):
        r0_v2 = lit.ref_load (v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !0;
        v3 = lit.ref_struct_ger (v1) [] [field: builtin.string "n"]: <(lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        lit.ref_store (r0_v2, v3) [] [mojito_place: mojito.place <Some(lit.struct <"Res" []>), Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), Absent>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Res___deinit__, mojito_symbol: builtin.string "Res.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block19v1(v4: lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>):
        r0_v5 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"StringLiteral" [Val(mojito.string <"del" : kgen.string >)]>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.string <"del" : kgen.string >)]>)> !1;
        v6 = lit.ref_struct_ger (v4) [] [field: builtin.string "n"]: <(lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        r1_v7 = lit.ref_load (v6) [] [mojito_place: mojito.place <Some(lit.struct <"Res" []>), Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !2;
        r2_v8 = kgen.call (r0_v5, r1_v7) [] [callee: kgen.func_symbol <"print1", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"del" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.string <"del" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )> !3;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, mojito_slots: mojito.slots <[<"n", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block20v1(v9: lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>):
        v10 = lit.var_decl () [] [mojito_var: mojito.var <"s", false>]: <() -> (lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v11 = lit.var_decl () [] [mojito_var: mojito.var <"i", false>]: <() -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        r0_v12 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <1>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <1>)]>)> !4;
        r27_v13 = mojito.literal_materialize (r0_v12) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <1>)]>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r1_v14 = kgen.struct_create (r27_v13) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !6;
        r2_v15 = kgen.call (r1_v14) [] [callee: kgen.func_symbol <"Res.__init__", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"Res" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Res" []>)> !7;
        lit.ref_store (r2_v15, v10) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Res" []>), true>]: <(lit.struct <"Res" []>, lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r3_v16 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>)> !8;
        r28_v17 = mojito.literal_materialize (r3_v16) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>) -> (kgen.simd <Known(1), Known(int)>)> !9;
        r4_v18 = kgen.struct_create (r28_v17) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !10;
        lit.ref_store (r4_v18, v11) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), false>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.loop () [] []: <() -> ()>
        {
          ^block21v1():
            r6_v25 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <3>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <3>)]>)> !11;
            r29_v26 = mojito.literal_materialize (r6_v25) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <3>)]>) -> (kgen.simd <Known(1), Known(int)>)> !12;
            r7_v27 = kgen.struct_create (r29_v26) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !13;
            r5_v28 = lit.ref_load (v11) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !14;
            r8_v29 = kgen.call (r5_v28, r7_v27) [] [callee: kgen.func_symbol <"int_lt", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)> !15;
            hlcf.if (r8_v29) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block22v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block23v1():
                hlcf.break () [] []: <() -> ()>
            };
            lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Absent]>]: <() -> ()>
            {
              ^block24v1():
                r9_v36 = lit.ref_load (v11) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !16;
                r10_v37 = lit.ref_load (v9) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !17;
                r11_v38 = kgen.call (r9_v36, r10_v37) [] [callee: kgen.func_symbol <"int_eq", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)> !18;
                hlcf.if (r11_v38) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block25v1():
                    r12_v39 = lit.ref_load (v11) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !19;
                    v40 = lit.ref_struct_ger (v10) [] [field: builtin.string "n"]: <(lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
                    r13_v41 = lit.ref_load (v40) [] [mojito_place: mojito.place <Some(lit.struct <"Res" []>), Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !20;
                    r14_v42 = kgen.call (r13_v41) [] [callee: kgen.func_symbol <"print2", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )> !21;
                    hlcf.return r12_v39
                }
                
                {
                  ^block26v1():
                    hlcf.yield () [] []: <() -> ()>
                };
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block27v1():
                v43 = lit.ref_struct_ger (v10) [] [field: builtin.string "n"]: <(lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
                r25_v44 = lit.ref_load (v43) [] [mojito_place: mojito.place <Some(lit.struct <"Res" []>), Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !22;
                r26_v45 = kgen.call (r25_v44) [] [callee: kgen.func_symbol <"print2", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )> !23;
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block28v1():
                hlcf.unreachable () [] []: <() -> ()>
            }
            
            {
              ^block29v1():
                hlcf.unreachable () [] []: <() -> ()>
            };
            r15_v30 = lit.ref_load (v11) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !24;
            r16_v31 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <1>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <1>)]>)> !25;
            r30_v32 = mojito.literal_materialize (r16_v31) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <1>)]>) -> (kgen.simd <Known(1), Known(int)>)> !26;
            r17_v33 = kgen.struct_create (r30_v32) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !27;
            r18_v34 = kgen.call (r15_v30, r17_v33) [] [callee: kgen.func_symbol <"int_add", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !28;
            r19_v35 = mojito.interiors_invalidate (v11) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !29;
            lit.ref_store (r18_v34, v11) [] [mojito_var_store: mojito.var_store <Absent, false>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
            hlcf.continue () [] []: <() -> ()>
        };
        v19 = lit.ref_struct_ger (v10) [] [field: builtin.string "n"]: <(lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        r20_v20 = lit.ref_load (v19) [] [mojito_place: mojito.place <Some(lit.struct <"Res" []>), Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !30;
        r21_v21 = kgen.call (r20_v20) [] [callee: kgen.func_symbol <"print2", []> : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )> !31;
        r23_v22 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <-1>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <-1>)]>)> !32;
        r31_v23 = mojito.literal_materialize (r23_v22) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <-1>)]>) -> (kgen.simd <Known(1), Known(int)>)> !33;
        r24_v24 = kgen.struct_create (r31_v23) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !34;
        hlcf.return r24_v24
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print1, mojito_symbol: builtin.string "print1", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"del" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"del" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print2, mojito_symbol: builtin.string "print2", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier int_lt, mojito_symbol: builtin.string "int_lt", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier int_eq, mojito_symbol: builtin.string "int_eq", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier int_add, mojito_symbol: builtin.string "int_add", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?, fused<mojito.span <90, 91, Some(0)>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?, fused<mojito.span <140, 145, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, fused<mojito.span <147, 153, Some(0)>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, fused<mojito.span <134, 154, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, fused<mojito.span <195, 196, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[?, fused<mojito.span <195, 196, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r27]]
!6 = @[fused[?, fused<mojito.span <195, 196, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!7 = @[fused[?, fused<mojito.span <191, 197, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!8 = @[fused[?, fused<mojito.span <210, 211, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!9 = @[fused[?, fused<mojito.span <210, 211, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r28]]
!10 = @[fused[?, fused<mojito.span <210, 211, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!11 = @[fused[?, fused<mojito.span <226, 227, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!12 = @[fused[?, fused<mojito.span <226, 227, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r29]]
!13 = @[fused[?, fused<mojito.span <226, 227, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!14 = @[fused[?, fused<mojito.span <222, 223, Some(2)>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!15 = @[fused[?, fused<mojito.span <222, 227, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!16 = @[fused[?, fused<mojito.span <257, 258, Some(2)>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!17 = @[fused[?, fused<mojito.span <262, 263, Some(0)>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r10]]
!18 = @[fused[?, fused<mojito.span <257, 263, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!19 = @[fused[?, fused<mojito.span <288, 289, Some(2)>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!20 = @[fused[?, fused<mojito.span <325, 328, Some(1)>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
!21 = @[fused[?, fused<mojito.span <319, 329, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
!22 = @[fused[?, fused<mojito.span <325, 328, Some(1)>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r25]]
!23 = @[fused[?, fused<mojito.span <319, 329, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r26]]
!24 = @[fused[?, fused<mojito.span <338, 339, Some(2)>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r15]]
!25 = @[fused[?, fused<mojito.span <343, 344, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r16]]
!26 = @[fused[?, fused<mojito.span <343, 344, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r30]]
!27 = @[fused[?, fused<mojito.span <343, 344, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!28 = @[fused[?, fused<mojito.span <338, 339, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r18]]
!29 = @[fused[?, fused<mojito.span <338, 339, Some(2)>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r19]]
!30 = @[fused[?, fused<mojito.span <355, 358, Some(1)>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r20]]
!31 = @[fused[?, fused<mojito.span <349, 359, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r21]]
!32 = @[fused[?, fused<mojito.span <371, 373, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r23]]
!33 = @[fused[?, fused<mojito.span <371, 373, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r31]]
!34 = @[fused[?, fused<mojito.span <371, 373, Absent>>["return_through_finally.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r24]]
