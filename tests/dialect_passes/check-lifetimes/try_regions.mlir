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
        r2_v8 = kgen.call (r0_v5, r1_v7) [] [callee: kgen.func_symbol <"print1", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"del" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.string <"del" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )> !3;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier fail, mojito_symbol: builtin.string "fail", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"n", false>]>, mojito_body: mojito.body <Var(1), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block20v1(v9: lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>):
        v10 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        r1_v11 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>)> !4;
        r6_v12 = mojito.literal_materialize (r1_v11) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>) -> (kgen.simd <Known(1), Known(int)>)> !5;
        r2_v13 = kgen.struct_create (r6_v12) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !6;
        r0_v14 = lit.ref_load (v9) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !7;
        r3_v15 = kgen.call (r0_v14, r2_v13) [] [callee: kgen.func_symbol <"int_gt", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)> !8;
        hlcf.if (r3_v15) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block21v1():
            r4_v16 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"StringLiteral" [Val(mojito.string <"boom" : kgen.string >)]>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.string <"boom" : kgen.string >)]>)> !9;
            r5_v17 = kgen.call (r4_v16) [] [callee: kgen.func_symbol <"Error", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"boom" : kgen.string >)]>) -> (lit.struct <"Error" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.string <"boom" : kgen.string >)]>) -> (lit.struct <"Error" []>)> !10;
            lit.ref_store (r5_v17, v10) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Error" []>), false>]: <(lit.struct <"Error" []>, lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block22v1():
            hlcf.yield () [] []: <() -> ()>
        };
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Error" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Var(8), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block23v1():
        v18 = lit.var_decl () [] [mojito_var: mojito.var <"outer", false>]: <() -> (lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v19 = lit.var_decl () [] [mojito_var: mojito.var <"i", false>]: <() -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v20 = lit.var_decl () [] [mojito_var: mojito.var <"e", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v21 = lit.var_decl () [] [mojito_var: mojito.var <"local", false>]: <() -> (lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v22 = lit.var_decl () [] [mojito_var: mojito.var <"e$binding135", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v23 = lit.var_decl () [] [mojito_var: mojito.var <"r", false>]: <() -> (lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v24 = lit.var_decl () [] [mojito_var: mojito.var <"g", false>]: <() -> (lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v25 = lit.var_decl () [] [mojito_var: mojito.var <"$try_error2", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        v26 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
        r0_v27 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>)> !11;
        r57_v28 = mojito.literal_materialize (r0_v27) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>) -> (kgen.simd <Known(1), Known(int)>)> !12;
        r1_v29 = kgen.struct_create (r57_v28) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !13;
        r2_v30 = kgen.call (r1_v29) [] [callee: kgen.func_symbol <"Res.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"Res" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Res" []>)> !14;
        lit.ref_store (r2_v30, v18) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Res" []>), true>]: <(lit.struct <"Res" []>, lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        r3_v31 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>)> !15;
        r58_v32 = mojito.literal_materialize (r3_v31) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>) -> (kgen.simd <Known(1), Known(int)>)> !16;
        r4_v33 = kgen.struct_create (r58_v32) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !17;
        lit.ref_store (r4_v33, v19) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), false>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.loop () [] []: <() -> ()>
        {
          ^block24v1():
            r6_v34 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <2>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <2>)]>)> !18;
            r59_v35 = mojito.literal_materialize (r6_v34) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <2>)]>) -> (kgen.simd <Known(1), Known(int)>)> !19;
            r7_v36 = kgen.struct_create (r59_v35) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !20;
            r5_v37 = lit.ref_load (v19) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !21;
            r8_v38 = kgen.call (r5_v37, r7_v36) [] [callee: kgen.func_symbol <"int_lt", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)> !22;
            hlcf.if (r8_v38) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block25v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block26v1():
                hlcf.break () [] []: <() -> ()>
            };
            lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Var(2)]>]: <() -> ()>
            {
              ^block27v1():
                r9_v45 = lit.ref_load (v19) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !23;
                r45_v46, r10_v47 = kgen.call (r9_v45, v20) [] [callee: kgen.func_symbol <"fail", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !24;
                hlcf.if (r45_v46) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block28v1():
                    lit.ownership_mark_initialized (v20) [] [mojito_place: mojito.place <Some(lit.struct <"Error" []>), Some(lit.struct <"Error" []>), Absent>]: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
                    lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
                }
                
                {
                  ^block29v1():
                    hlcf.yield () [] []: <() -> ()>
                };
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block30v1():
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block31v1():
                hlcf.unreachable () [] []: <() -> ()>
            }
            
            {
              ^block32v1():
                r11_v48 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <10>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <10>)]>)> !25;
                r60_v49 = mojito.literal_materialize (r11_v48) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <10>)]>) -> (kgen.simd <Known(1), Known(int)>)> !26;
                r12_v50 = kgen.struct_create (r60_v49) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !27;
                r13_v51 = lit.ref_load (v19) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !28;
                r14_v52 = kgen.call (r12_v50, r13_v51) [] [callee: kgen.func_symbol <"int_add", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !29;
                r15_v53 = kgen.call (r14_v52) [] [callee: kgen.func_symbol <"Res.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"Res" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Res" []>)> !30;
                lit.ref_store (r15_v53, v21) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Res" []>), true>]: <(lit.struct <"Res" []>, lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
                r16_v54 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"StringLiteral" [Val(mojito.string <"caught" : kgen.string >)]>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.string <"caught" : kgen.string >)]>)> !31;
                v55 = lit.ref_struct_ger (v21) [] [field: builtin.string "n"]: <(lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
                r17_v56 = lit.ref_load (v55) [] [mojito_place: mojito.place <Some(lit.struct <"Res" []>), Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !32;
                r18_v57 = kgen.call (r16_v54, r17_v56) [] [callee: kgen.func_symbol <"print2", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"caught" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.string <"caught" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )> !33;
                lit.try_yield () [] []: <() -> ()>
            };
            r19_v39 = lit.ref_load (v19) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !34;
            r20_v40 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <1>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <1>)]>)> !35;
            r61_v41 = mojito.literal_materialize (r20_v40) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <1>)]>) -> (kgen.simd <Known(1), Known(int)>)> !36;
            r21_v42 = kgen.struct_create (r61_v41) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !37;
            r22_v43 = kgen.call (r19_v39, r21_v42) [] [callee: kgen.func_symbol <"int_add", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !38;
            r23_v44 = mojito.interiors_invalidate (v19) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !39;
            lit.ref_store (r22_v43, v19) [] [mojito_var_store: mojito.var_store <Absent, false>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
            hlcf.continue () [] []: <() -> ()>
        };
        lit.try () [] [label: builtin.string "try<1>", mojito_try_error_slots: mojito.try_error_slots <[Var(4)]>]: <() -> ()>
        {
          ^block33v1():
            r24_v58 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>)> !40;
            r62_v59 = mojito.literal_materialize (r24_v58) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>) -> (kgen.simd <Known(1), Known(int)>)> !41;
            r25_v60 = kgen.struct_create (r62_v59) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !42;
            r47_v61, r26_v62 = kgen.call (r25_v60, v22) [] [callee: kgen.func_symbol <"fail", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !43;
            hlcf.if (r47_v61) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block34v1():
                lit.ownership_mark_initialized (v22) [] [mojito_place: mojito.place <Some(lit.struct <"Error" []>), Some(lit.struct <"Error" []>), Absent>]: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
                lit.try_raise () [] [label: builtin.string "try<1>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
            }
            
            {
              ^block35v1():
                hlcf.yield () [] []: <() -> ()>
            };
            r27_v63 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"StringLiteral" [Val(mojito.string <"body" : kgen.string >)]>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.string <"body" : kgen.string >)]>)> !44;
            v64 = lit.ref_struct_ger (v18) [] [field: builtin.string "n"]: <(lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
            r28_v65 = lit.ref_load (v64) [] [mojito_place: mojito.place <Some(lit.struct <"Res" []>), Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !45;
            r29_v66 = kgen.call (r27_v63, r28_v65) [] [callee: kgen.func_symbol <"print3", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"body" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.string <"body" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )> !46;
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block36v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block37v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block38v1():
            lit.try_yield () [] []: <() -> ()>
        };
        mojito.var_declare (v25) [] []: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
        lit.try () [] [label: builtin.string "try<2>", mojito_try_error_slots: mojito.try_error_slots <[Var(7)]>]: <() -> ()>
        {
          ^block39v1():
            r30_v67 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>)> !47;
            r63_v68 = mojito.literal_materialize (r30_v67) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <0>)]>) -> (kgen.simd <Known(1), Known(int)>)> !48;
            r31_v69 = kgen.struct_create (r63_v68) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !49;
            r49_v70, r32_v71 = kgen.call (r31_v69, v25) [] [callee: kgen.func_symbol <"fail", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !50;
            hlcf.if (r49_v70) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block40v1():
                lit.ownership_mark_initialized (v25) [] [mojito_place: mojito.place <Some(lit.struct <"Error" []>), Some(lit.struct <"Error" []>), Absent>]: <(lit.ref <lit.struct <"Error" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
                lit.try_raise () [] [label: builtin.string "try<2>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
            }
            
            {
              ^block41v1():
                hlcf.yield () [] []: <() -> ()>
            };
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block42v1():
            r33_v72 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <7>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <7>)]>)> !51;
            r65_v73 = mojito.literal_materialize (r33_v72) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <7>)]>) -> (kgen.simd <Known(1), Known(int)>)> !52;
            r34_v74 = kgen.struct_create (r65_v73) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !53;
            r35_v75 = kgen.call (r34_v74) [] [callee: kgen.func_symbol <"Res.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"Res" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Res" []>)> !54;
            lit.ref_store (r35_v75, v23) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Res" []>), true>]: <(lit.struct <"Res" []>, lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
            r36_v76 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"StringLiteral" [Val(mojito.string <"else" : kgen.string >)]>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.string <"else" : kgen.string >)]>)> !55;
            v77 = lit.ref_struct_ger (v23) [] [field: builtin.string "n"]: <(lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
            r37_v78 = lit.ref_load (v77) [] [mojito_place: mojito.place <Some(lit.struct <"Res" []>), Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !56;
            r38_v79 = kgen.call (r36_v76, r37_v78) [] [callee: kgen.func_symbol <"print5", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"else" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.string <"else" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )> !57;
            r51_v80 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <8>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <8>)]>)> !58;
            r66_v81 = mojito.literal_materialize (r51_v80) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <8>)]>) -> (kgen.simd <Known(1), Known(int)>)> !59;
            r52_v82 = kgen.struct_create (r66_v81) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !60;
            r53_v83 = kgen.call (r52_v82) [] [callee: kgen.func_symbol <"Res.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"Res" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Res" []>)> !61;
            lit.ref_store (r53_v83, v24) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Res" []>), true>]: <(lit.struct <"Res" []>, lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
            r54_v84 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"StringLiteral" [Val(mojito.string <"finally" : kgen.string >)]>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.string <"finally" : kgen.string >)]>)> !62;
            v85 = lit.ref_struct_ger (v24) [] [field: builtin.string "n"]: <(lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
            r55_v86 = lit.ref_load (v85) [] [mojito_place: mojito.place <Some(lit.struct <"Res" []>), Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !63;
            r56_v87 = kgen.call (r54_v84, r55_v86) [] [callee: kgen.func_symbol <"print4", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"finally" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.string <"finally" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )> !64;
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block43v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block44v1():
            r39_v88 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"IntLiteral" [Val(pop.int_literal <8>)]>]: <() -> (lit.struct <"IntLiteral" [Val(pop.int_literal <8>)]>)> !65;
            r64_v89 = mojito.literal_materialize (r39_v88) [] []: <(lit.struct <"IntLiteral" [Val(pop.int_literal <8>)]>) -> (kgen.simd <Known(1), Known(int)>)> !66;
            r40_v90 = kgen.struct_create (r64_v89) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !67;
            r41_v91 = kgen.call (r40_v90) [] [callee: kgen.func_symbol <"Res.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"Res" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <0, Default>>, <[<"n", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Res" []>)> !68;
            lit.ref_store (r41_v91, v24) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Res" []>), true>]: <(lit.struct <"Res" []>, lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()>;
            r42_v92 = kgen.param_constant () [] [value: lit.struct <[]> : lit.struct <"StringLiteral" [Val(mojito.string <"finally" : kgen.string >)]>]: <() -> (lit.struct <"StringLiteral" [Val(mojito.string <"finally" : kgen.string >)]>)> !69;
            v93 = lit.ref_struct_ger (v24) [] [field: builtin.string "n"]: <(lit.ref <lit.struct <"Res" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)>;
            r43_v94 = lit.ref_load (v93) [] [mojito_place: mojito.place <Some(lit.struct <"Res" []>), Some(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>), Absent>]: <(lit.ref <lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)> !70;
            r44_v95 = kgen.call (r42_v92, r43_v94) [] [callee: kgen.func_symbol <"print4", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"finally" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"StringLiteral" [Val(mojito.string <"finally" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )> !71;
            lit.try_yield () [] []: <() -> ()>
        };
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print1, mojito_symbol: builtin.string "print1", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"del" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"del" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print2, mojito_symbol: builtin.string "print2", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"caught" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"caught" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print3, mojito_symbol: builtin.string "print3", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"body" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"body" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print4, mojito_symbol: builtin.string "print4", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"finally" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"finally" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print5, mojito_symbol: builtin.string "print5", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"else" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"else" : kgen.string >)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Error, mojito_symbol: builtin.string "Error", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"boom" : kgen.string >)]>) -> (lit.struct <"Error" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"StringLiteral" [Val(mojito.string <"boom" : kgen.string >)]>) -> (lit.struct <"Error" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier int_gt, mojito_symbol: builtin.string "int_gt", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier int_lt, mojito_symbol: builtin.string "int_lt", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"Bool" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier int_add, mojito_symbol: builtin.string "int_add", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>, <"a1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>, lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>) -> (lit.struct <"SIMD" [Val(lit.struct <["_mlir_value": kgen.dtype_constant <int>]> : lit.struct <"DType" []>), Val(lit.struct <["_mlir_value": mojito.integer <1: index>]> : lit.struct <"SIMDLength" []>)]>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[fused[?, fused<mojito.span <90, 91, Some(0)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?, fused<mojito.span <140, 145, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, fused<mojito.span <147, 153, Some(0)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, fused<mojito.span <134, 154, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, fused<mojito.span <193, 194, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[?, fused<mojito.span <193, 194, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!6 = @[fused[?, fused<mojito.span <193, 194, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!7 = @[fused[?, fused<mojito.span <189, 190, Some(0)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!8 = @[fused[?, fused<mojito.span <189, 194, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!9 = @[fused[?, fused<mojito.span <216, 222, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!10 = @[fused[?, fused<mojito.span <210, 223, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!11 = @[fused[?, fused<mojito.span <265, 266, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!12 = @[fused[?, fused<mojito.span <265, 266, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r57]]
!13 = @[fused[?, fused<mojito.span <265, 266, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!14 = @[fused[?, fused<mojito.span <261, 267, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!15 = @[fused[?, fused<mojito.span <280, 281, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!16 = @[fused[?, fused<mojito.span <280, 281, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r58]]
!17 = @[fused[?, fused<mojito.span <280, 281, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!18 = @[fused[?, fused<mojito.span <296, 297, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!19 = @[fused[?, fused<mojito.span <296, 297, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r59]]
!20 = @[fused[?, fused<mojito.span <296, 297, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!21 = @[fused[?, fused<mojito.span <292, 293, Some(1)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!22 = @[fused[?, fused<mojito.span <292, 297, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!23 = @[fused[?, fused<mojito.span <329, 330, Some(1)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!24 = @[fused[?, ?, fused<mojito.span <324, 331, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r45, r10]]
!25 = @[fused[?, fused<mojito.span <378, 380, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!26 = @[fused[?, fused<mojito.span <378, 380, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r60]]
!27 = @[fused[?, fused<mojito.span <378, 380, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r12]]
!28 = @[fused[?, fused<mojito.span <383, 384, Some(1)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
!29 = @[fused[?, fused<mojito.span <378, 384, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r14]]
!30 = @[fused[?, fused<mojito.span <374, 385, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r15]]
!31 = @[fused[?, fused<mojito.span <404, 412, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r16]]
!32 = @[fused[?, fused<mojito.span <414, 421, Some(3)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r17]]
!33 = @[fused[?, fused<mojito.span <386, 422, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r18]]
!34 = @[fused[?, fused<mojito.span <431, 432, Some(1)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r19]]
!35 = @[fused[?, fused<mojito.span <436, 437, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r20]]
!36 = @[fused[?, fused<mojito.span <436, 437, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r61]]
!37 = @[fused[?, fused<mojito.span <436, 437, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r21]]
!38 = @[fused[?, fused<mojito.span <431, 432, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r22]]
!39 = @[fused[?, fused<mojito.span <431, 432, Some(1)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r23]]
!40 = @[fused[?, fused<mojito.span <460, 461, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r24]]
!41 = @[fused[?, fused<mojito.span <460, 461, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r62]]
!42 = @[fused[?, fused<mojito.span <460, 461, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r25]]
!43 = @[fused[?, ?, fused<mojito.span <455, 462, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r47, r26]]
!44 = @[fused[?, fused<mojito.span <477, 483, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r27]]
!45 = @[fused[?, fused<mojito.span <485, 492, Some(0)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r28]]
!46 = @[fused[?, fused<mojito.span <463, 493, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r29]]
!47 = @[fused[?, fused<mojito.span <543, 544, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r30]]
!48 = @[fused[?, fused<mojito.span <543, 544, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r63]]
!49 = @[fused[?, fused<mojito.span <543, 544, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r31]]
!50 = @[fused[?, ?, fused<mojito.span <538, 545, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r49, r32]]
!51 = @[fused[?, fused<mojito.span <601, 602, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r33]]
!52 = @[fused[?, fused<mojito.span <601, 602, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r65]]
!53 = @[fused[?, fused<mojito.span <601, 602, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r34]]
!54 = @[fused[?, fused<mojito.span <597, 603, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r35]]
!55 = @[fused[?, fused<mojito.span <618, 624, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r36]]
!56 = @[fused[?, fused<mojito.span <626, 629, Some(5)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r37]]
!57 = @[fused[?, fused<mojito.span <604, 630, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r38]]
!58 = @[fused[?, fused<mojito.span <664, 665, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r51]]
!59 = @[fused[?, fused<mojito.span <664, 665, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r66]]
!60 = @[fused[?, fused<mojito.span <664, 665, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r52]]
!61 = @[fused[?, fused<mojito.span <660, 666, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r53]]
!62 = @[fused[?, fused<mojito.span <681, 690, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r54]]
!63 = @[fused[?, fused<mojito.span <692, 695, Some(6)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r55]]
!64 = @[fused[?, fused<mojito.span <667, 696, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r56]]
!65 = @[fused[?, fused<mojito.span <664, 665, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r39]]
!66 = @[fused[?, fused<mojito.span <664, 665, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r64]]
!67 = @[fused[?, fused<mojito.span <664, 665, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r40]]
!68 = @[fused[?, fused<mojito.span <660, 666, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r41]]
!69 = @[fused[?, fused<mojito.span <681, 690, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r42]]
!70 = @[fused[?, fused<mojito.span <692, 695, Some(6)>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r43]]
!71 = @[fused[?, fused<mojito.span <667, 696, Absent>>["try_regions.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r44]]
