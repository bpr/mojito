builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Counter, mojito_symbol: builtin.string "Counter", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "n", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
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
        r1_v1 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !1;
        r3_v2 = kgen.struct_gep (r2_v0) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !2;
        pop.store (r1_v1, r3_v2) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier Counter_get, mojito_symbol: builtin.string "Counter.get", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked : lit.origin <Known(true)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked : lit.origin <Known(true)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(r1_v3: kgen.pointer <lit.struct <"Counter" []>, Known(0)>) !3:
        r2_v4 = kgen.struct_gep (r1_v3) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !4;
        r0_v5 = mojito.pointer_convert (r2_v4) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Counter.get", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Counter.get", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>, Known(0)>)> !5;
        hlcf.return r0_v5
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier print, mojito_symbol: builtin.string "print", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <4: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block12v1(r0_v6: lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) !6:
        hlcf.return 
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block13v1():
        r14_v7 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Counter" []>, Known(0)>)> !7;
        r15_v8 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>)> !8;
        r16_v9 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>)> !9;
        r21_v10 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Counter" []>, Known(0)>)> !10;
        pop.stack_alloc_lifetime_start (r21_v10) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> ()>;
        r22_v11 = kgen.call (r21_v10) [] [callee: kgen.func_symbol <"Counter.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Counter" []>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (kgen.none )> !11;
        r0_v12 = pop.load (r21_v10) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (lit.struct <"Counter" []>)> !12;
        pop.stack_alloc_lifetime_end (r21_v10) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> ()>;
        pop.store (r0_v12, r14_v7) [] []: <(lit.struct <"Counter" []>, kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> ()>;
        r2_v13 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(5))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !13;
        r4_v14 = mojito.pointer_convert (r14_v7) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (lit.ref <lit.struct <"Counter" []>, Untracked : lit.origin <Known(true)>, Known(0)>)> !14;
        r5_v15 = kgen.call (r4_v14) [] [callee: kgen.func_symbol <"Counter.get", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked : lit.origin <Known(true)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Counter" []>, Untracked : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>)> !15;
        pop.store (r5_v15, r15_v8) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()>;
        r17_v16 = pop.load (r15_v8) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>)> !16;
        r18_v17 = lit.ref_to_pointer (r17_v16) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !17;
        pop.store (r2_v13, r18_v17) [] []: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()>;
        r8_v18 = mojito.pointer_convert (r14_v7) [] []: <(kgen.pointer <lit.struct <"Counter" []>, Known(0)>) -> (lit.ref <lit.struct <"Counter" []>, Untracked : lit.origin <Known(true)>, Known(0)>)> !18;
        r9_v19 = kgen.call (r8_v18) [] [callee: kgen.func_symbol <"Counter.get", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Untracked : lit.origin <Known(true)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Counter" []>, Untracked : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>)> !19;
        pop.store (r9_v19, r16_v9) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> ()>;
        r19_v20 = pop.load (r16_v9) [] []: <(kgen.pointer <lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>, Known(0)>) -> (lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>)> !20;
        r20_v21 = lit.ref_to_pointer (r19_v20) [] []: <(lit.ref <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Field<Local(131) : lit.origin <Known(true)>, "n"> : lit.origin <Known(true)>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !21;
        r11_v22 = pop.load (r20_v21) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !22;
        r13_v23 = kgen.call (r11_v22) [] [callee: kgen.func_symbol <"print", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>) -> (kgen.none )> !23;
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
!7 = @[name: "c", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r14]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!10 = @[fused[?, fused<mojito.span <170, 179, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r21]]
!11 = @[fused[?, fused<mojito.span <170, 179, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r22]]
!12 = @[fused[?, fused<mojito.span <170, 179, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!13 = @[fused[?, fused<mojito.span <194, 195, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!14 = @[fused[?, fused<mojito.span <180, 185, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!15 = @[fused[?, fused<mojito.span <180, 191, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!16 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r17]]
!17 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r18]]
!18 = @[fused[?, fused<mojito.span <206, 207, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!19 = @[fused[?, fused<mojito.span <206, 213, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!20 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r19]]
!21 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r20]]
!22 = @[fused[?, fused<mojito.span <206, 213, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r11]]
!23 = @[fused[?, fused<mojito.span <196, 214, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r13]]
