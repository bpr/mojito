builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier SIMD, mojito_symbol: builtin.string "SIMD", params: builtin.type kgen.generator <[lit.struct <"DType" []>, lit.struct <"SIMDLength" []>], kgen.none , <[<"dtype", PosOrKw, NotVararg, Absent>, <"length", PosOrKw, NotVararg, Absent>] {}>, [Value<"SIMD", 0>, Value<"SIMD", 1>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.simd", [], [], [], false, [], [], []>]: <() -> ()>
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
    kgen.generator () [] [builtin_sym_name: builtin.identifier count, mojito_symbol: builtin.string "count", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"count", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1():
        r14_v0 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>)> !0;
        r0_v1 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !1;
        pop.stack_alloc_lifetime_start (r14_v0) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()>;
        pop.store (r0_v1, r14_v0) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> ()>;
        hlcf.comptime_for () [] [initial: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$comptime$count$0" []>)>, kgen.param_decl_ref <"count", 0, "n"> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>, hasNext: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_has_next" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"Bool" []>, getNextIter: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_next_iter" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>, paramDecl: kgen.param_decl <<"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>>, mojito_next_value: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_next_value" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> ()>
        {
          ^block11v1():
            hlcf.comptime_if () [] [conds: builtin.vec [kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"Bool" []>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_has_next" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"Bool" []>]]: <() -> ()>
            {
              ^block12v1():
                r1_v3 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]> | Constant(Int(1))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !2;
                r2_v4 = kgen.param_constant () [] [value: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_next_value" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !3;
                r9_v5 = mojito.field_get (r2_v4) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !4;
                r10_v6 = mojito.field_get (r1_v3) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !5;
                r3_v7 = pop.cmp (r9_v5, r10_v6) [] [pred: kgen.cmp_pred <Eq>]: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (lit.struct <"Bool" []>)> !6;
                hlcf.if (r3_v7) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block13v1():
                    hlcf.comptime_for_break () [] []: <() -> ()>
                }
                
                {
                  ^block14v1():
                    hlcf.yield () [] []: <() -> ()>
                };
                r4_v8 = pop.load (r14_v0) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !7;
                r5_v9 = kgen.param_constant () [] [value: kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.type , lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)>, <[Unspelled, Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"__module$std$builtin$$stubs$paramfor_next_value" []>)>, mojito.param <kgen.type  | Constant(Type(lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>))>, kgen.param_decl_ref <"$comptime_for@cases.mojo:10..18", 0, "$iter"> : lit.struct <"__module$std$range$_ZeroStartingRange" [Val(mojito.param <kgen.dtype  | Constant(Dtype(int))>)]>]> : lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !8;
                r11_v10 = mojito.field_get (r4_v8) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !9;
                r12_v11 = mojito.field_get (r5_v9) [] [field: builtin.string "_mlir_value"]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.simd <Known(1), Known(int)>)> !10;
                r13_v12 = pop.add (r11_v10, r12_v11) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !11;
                r6_v13 = kgen.struct_create (r13_v12) [] []: <(kgen.simd <Known(1), Known(int)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !12;
                r8_v14 = kgen.call (r6_v13) [] [callee: kgen.func_symbol <"print", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.none )> !13;
                hlcf.comptime_for_continue () [] []: <() -> ()>
            }
            
            {
              ^block15v1():
                hlcf.comptime_for_break () [] []: <() -> ()>
            };
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block16v1():
            hlcf.unreachable () [] []: <() -> ()>
        };
        r7_v2 = pop.load (r14_v0) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>)> !14;
        hlcf.return r7_v2
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier print, mojito_symbol: builtin.string "print", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"a0", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.integer <1: index>]>)>)]>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = @[name: "total", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r14]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r9]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r10]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r4]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r8]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
