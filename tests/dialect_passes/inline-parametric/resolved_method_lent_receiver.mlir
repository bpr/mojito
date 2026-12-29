builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Scaled, mojito_symbol: builtin.string "Scaled", params: builtin.type kgen.generator <[lit.trait <"Scaled">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Scaled", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_scaled_ov__ct_k, mojito_symbol: builtin.string "__trait_dispatch.scaled$ov$$ct$k", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"k", PosOrKw, NotVararg, Absent>] {}>, [Value<"Scaled.scaled", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, sourceName: builtin.string "scaled", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block3v1(v0: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Viewed, mojito_symbol: builtin.string "Viewed", params: builtin.type kgen.generator <[lit.trait <"Viewed">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Viewed", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block4v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_view_ov_, mojito_symbol: builtin.string "__trait_dispatch.view$ov$", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"Viewed.view", 0, "$self_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"Viewed.view", 0, "$self_is_mut">)>]>>>>)>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Ref], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Viewed.view", 0>, Origin<"Viewed.view", 1, 1, true, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, sourceName: builtin.string "view", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block5v1(v1: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Cell, mojito_symbol: builtin.string "Cell", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Viewed">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"d2", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block6v1():
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block7v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block8v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block9v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block10v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block11v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block12v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block13v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Viewed"]: <() -> ()>
        {
          ^block14v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.view$ov$", value: builtin.string "Cell.view"]: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier M, mojito_symbol: builtin.string "M", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Scaled">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"d2", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block15v1():
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block16v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block17v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block18v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block19v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block20v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block21v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block22v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Scaled"]: <() -> ()>
        {
          ^block23v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.scaled$ov$$ct$k", value: builtin.string "M.scaled"]: <() -> ()>
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Cell_view, mojito_symbol: builtin.string "Cell.view", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"Cell.view", 0, "$self_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"Cell.view", 0, "$self_is_mut">)>]>>>>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Binder(1) : lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"Cell.view", 0, "$self_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"Cell.view", 0, "$self_is_mut">)>]>>>>)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Ref], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Cell.view", 0>, Origin<"Cell.view", 1, 1, true, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [<"Cell.view", 0>], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block24v1(r2_v2: kgen.pointer <lit.struct <"Cell" []>, Known(0)>) !0:
        r3_v3 = kgen.struct_gep (r2_v2) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !1;
        r0_v4 = pop.load (r3_v3) [] []: <(kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !2;
        hlcf.return r0_v4
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Cell___init__, mojito_symbol: builtin.string "Cell.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"Cell" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <Default, [Plain], Plain>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block25v1(r1_v5: lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, r3_v6: kgen.pointer <lit.struct <"Cell" []>, Known(0)>) !3:
        r4_v7 = kgen.struct_gep (r3_v6) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !4;
        pop.store (r1_v5, r4_v7) [] []: <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()> !5;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier M_scaled, mojito_symbol: builtin.string "M.scaled", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"k", PosOrKw, NotVararg, Absent>] {}>, [Value<"M.scaled", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"M" []>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [0], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block26v1(r1_v8: kgen.pointer <lit.struct <"M" []>, Known(0)>) !6:
        r0_v9 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | DeclRef(<"M.scaled", 0, "k">)>]: <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !7;
        hlcf.return r0_v9
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier M___init__, mojito_symbol: builtin.string "M.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"M" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <Default, [Plain], Plain>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"M" []>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block27v1(r1_v10: lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, r3_v11: kgen.pointer <lit.struct <"M" []>, Known(0)>) !8:
        r4_v12 = kgen.struct_gep (r3_v11) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"M" []>, Known(0)>) -> (kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>)> !9;
        pop.store (r1_v10, r4_v12) [] []: <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, Known(0)>) -> ()> !10;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier look, mojito_symbol: builtin.string "look", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>]>>>>)>, lit.trait <"Viewed">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"look", 2, "T"> ["Viewed"]; ; >>, Binder(1) : lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>]>>>>)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Ref], <false, false>, <Default, [Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"$x_is_mut", Inferred, NotVararg, Absent>, <"$x_is_origin", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>] {}>, [Value<"look", 0>, Origin<"look", 1, 1, true, Absent>, Type<"look", 2, Absent, Absent>]>, inlineLevel: builtin.integer <1: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"look", 2, "T"> ["Viewed"]; ; >>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block28v1(r2_v13: kgen.pointer <kgen.param <Binder<<"look", 2, "T"> ["Viewed"]; ; >>, Known(0)>) !11:
        r0_v14 = mojito.pointer_convert (r2_v13) [] []: <(kgen.pointer <kgen.param <Binder<<"look", 2, "T"> ["Viewed"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"look", 2, "T"> ["Viewed"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>]>>>>)>, Known(0)>)> !12;
        r1_v15 = kgen.call_param (r0_v14) [] [callee: kgen.get_witness <kgen.param <Binder<<"look", 2, "T"> ["Viewed"]; ; >>, "Viewed", "__trait_dispatch.view$ov$" : kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"Viewed.view", 0, "$self_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"Viewed.view", 0, "$self_is_mut">)>]>>>>)>], kgen.func <builtin.function <(kgen.param <SelfType>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Ref], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Viewed.view", 0>, Origin<"Viewed.view", 1, 1, true, Absent>]>>, mojito_call_param: mojito.call_param <true, false, Absent, false, Some(Imm), kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"Viewed.view", 0, "$self_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"Viewed.view", 0, "$self_is_mut">)>]>>>>)>], kgen.none , <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Viewed.view", 0>, Origin<"Viewed.view", 1, 1, true, Absent>]>, [Val(<kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>), Origin<Binder(1), Origin>], Absent, []>]: <(lit.ref <kgen.param <Binder<<"look", 2, "T"> ["Viewed"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>]>>>>)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !13;
        hlcf.return r1_v15
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier apply, mojito_symbol: builtin.string "apply", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Scaled">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"apply", 0, "T"> ["Scaled"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"apply", 0, Absent, Absent>]>, inlineLevel: builtin.integer <1: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"apply", 0, "T"> ["Scaled"]; ; >>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block29v1(r2_v16: kgen.pointer <kgen.param <Binder<<"apply", 0, "T"> ["Scaled"]; ; >>, Known(0)>) !14:
        r0_v17 = mojito.pointer_convert (r2_v16) [] []: <(kgen.pointer <kgen.param <Binder<<"apply", 0, "T"> ["Scaled"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"apply", 0, "T"> ["Scaled"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !15;
        r1_v18 = kgen.call_param (r0_v17) [] [callee: kgen.get_witness <kgen.param <Binder<<"apply", 0, "T"> ["Scaled"]; ; >>, "Scaled", "__trait_dispatch.scaled$ov$$ct$k" : kgen.generator <[lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"k", PosOrKw, NotVararg, Absent>] {}>, [Value<"Scaled.scaled", 0>]>>, mojito_call_param: mojito.call_param <true, false, Absent, false, Absent, kgen.generator <[lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>], kgen.none , <[<"k", PosOrKw, NotVararg, Absent>] {}>, [Value<"Scaled.scaled", 0>]>, [Val(<lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(3))>)], Absent, [<Some("k"), false, Absent>]>]: <(lit.ref <kgen.param <Binder<<"apply", 0, "T"> ["Scaled"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !16;
        hlcf.return r1_v18
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier run, mojito_symbol: builtin.string "run", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block30v1():
        r2_v19 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(5))>]: <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !17;
        r7_v20 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Cell" []>, Known(0)>)> !18;
        r8_v21 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Cell" []>, Known(0)>)> !19;
        pop.stack_alloc_lifetime_start (r8_v21) [] []: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> ()> !20;
        r9_v22 = kgen.call (r2_v19, r8_v21) [] [callee: kgen.func_symbol <"Cell.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"Cell" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <Default, [Plain], Plain>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (kgen.none )> !21;
        r3_v23 = pop.load (r8_v21) [] []: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (lit.struct <"Cell" []>)> !22;
        pop.stack_alloc_lifetime_end (r8_v21) [] []: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> ()> !23;
        pop.stack_alloc_lifetime_start (r7_v20) [] []: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> ()> !24;
        pop.store (r3_v23, r7_v20) [] []: <(lit.struct <"Cell" []>, kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> ()> !25;
        r4_v24 = mojito.pointer_convert (r7_v20) [] []: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> (lit.ref <lit.struct <"Cell" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !26;
        r5_v25 = kgen.call (r4_v24) [] [callee: kgen.func_symbol <"look", [Val(<kgen.simd <Known(1), Known(bool)> | Constant(Simd<bool [Bool(true)]>)>), Origin<Local(383), Origin>, Ty(lit.struct <"Cell" []>)] : kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>]>>>>)>, lit.trait <"Viewed">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"look", 2, "T"> ["Viewed"]; ; >>, Binder(1) : lit.origin <Expr(<lit.struct <"Bool" []> | StructValue<["_mlir_value": <kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>], <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [<kgen.simd <Known(1), Known(bool)> | DeclRef(<"look", 0, "$x_is_mut">)>]>>>>)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Ref], <false, false>, <Default, [Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"$x_is_mut", Inferred, NotVararg, Absent>, <"$x_is_origin", Inferred, NotVararg, Absent>, <"T", PosOrKw, NotVararg, Absent>] {}>, [Value<"look", 0>, Origin<"look", 1, 1, true, Absent>, Type<"look", 2, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Cell" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !27;
        pop.stack_alloc_lifetime_end (r7_v20) [] []: <(kgen.pointer <lit.struct <"Cell" []>, Known(0)>) -> ()> !28;
        hlcf.return r5_v25
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier run_scaled, mojito_symbol: builtin.string "run_scaled", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block31v1():
        r2_v26 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]> | Constant(Int(4))>]: <() -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !29;
        r6_v27 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"M" []>, Known(0)>)> !30;
        r7_v28 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"M" []>, Known(0)>)> !31;
        pop.stack_alloc_lifetime_start (r7_v28) [] []: <(kgen.pointer <lit.struct <"M" []>, Known(0)>) -> ()> !32;
        r8_v29 = kgen.call (r2_v26, r7_v28) [] [callee: kgen.func_symbol <"M.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, lit.struct <"M" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <Default, [Plain], Plain>>, <[<"v", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>, kgen.pointer <lit.struct <"M" []>, Known(0)>) -> (kgen.none )> !33;
        r3_v30 = pop.load (r7_v28) [] []: <(kgen.pointer <lit.struct <"M" []>, Known(0)>) -> (lit.struct <"M" []>)> !34;
        pop.stack_alloc_lifetime_end (r7_v28) [] []: <(kgen.pointer <lit.struct <"M" []>, Known(0)>) -> ()> !35;
        pop.stack_alloc_lifetime_start (r6_v27) [] []: <(kgen.pointer <lit.struct <"M" []>, Known(0)>) -> ()> !36;
        pop.store (r3_v30, r6_v27) [] []: <(lit.struct <"M" []>, kgen.pointer <lit.struct <"M" []>, Known(0)>) -> ()> !37;
        r4_v31 = mojito.pointer_convert (r6_v27) [] []: <(kgen.pointer <lit.struct <"M" []>, Known(0)>) -> (lit.ref <lit.struct <"M" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !38;
        r5_v32 = kgen.call (r4_v31) [] [callee: kgen.func_symbol <"apply", [Ty(lit.struct <"M" []>)] : kgen.generator <[lit.trait <"Scaled">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"apply", 0, "T"> ["Scaled"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"apply", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"M" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>)> !39;
        pop.stack_alloc_lifetime_end (r6_v27) [] []: <(kgen.pointer <lit.struct <"M" []>, Known(0)>) -> ()> !40;
        hlcf.return r5_v32
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!1 = @[fused[fused<mojito.span <158, 164, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r3]]
!2 = @[fused[fused<mojito.span <158, 164, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <158, 164, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1, r3]]
!4 = @[fused[fused<mojito.span <59, 164, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r4]]
!5 = @[fused[fused<mojito.span <59, 164, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
!6 = @[fused[?]], [builtin_given_names = builtin.given_names [r1]]
!7 = @[fused[fused<mojito.span <334, 335, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <334, 335, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1, r3]]
!9 = @[fused[fused<mojito.span <232, 335, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r4]]
!10 = @[fused[fused<mojito.span <232, 335, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
!11 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!12 = @[fused[fused<mojito.span <402, 403, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <402, 403, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!13 = @[fused[fused<mojito.span <402, 410, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <402, 410, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!14 = @[fused[?]], [builtin_given_names = builtin.given_names [r2]]
!15 = @[fused[fused<mojito.span <474, 475, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <474, 475, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!16 = @[fused[fused<mojito.span <474, 487, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <474, 487, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!17 = @[fused[fused<mojito.span <525, 526, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <525, 526, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!18 = @[name: "c", loc: (fused[fused<mojito.span <520, 527, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r7]]
!19 = @[fused[fused<mojito.span <520, 527, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <520, 527, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!20 = @[fused[fused<mojito.span <520, 527, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
!21 = @[fused[fused<mojito.span <520, 527, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <520, 527, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r9]]
!22 = @[fused[fused<mojito.span <520, 527, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <520, 527, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!23 = @[fused[fused<mojito.span <520, 527, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
!24 = @[fused[fused<mojito.span <520, 527, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
!25 = @[fused[fused<mojito.span <520, 527, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
!26 = @[fused[fused<mojito.span <544, 545, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <544, 545, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!27 = @[fused[fused<mojito.span <539, 546, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <539, 546, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!28 = @[fused[fused<mojito.span <539, 546, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
!29 = @[fused[fused<mojito.span <593, 594, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <593, 594, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!30 = @[fused[fused<mojito.span <585, 596, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], ?]], [builtin_given_names = builtin.given_names [r6]]
!31 = @[fused[fused<mojito.span <591, 595, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <591, 595, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r7]]
!32 = @[fused[fused<mojito.span <591, 595, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
!33 = @[fused[fused<mojito.span <591, 595, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <591, 595, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r8]]
!34 = @[fused[fused<mojito.span <591, 595, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <591, 595, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r3]]
!35 = @[fused[fused<mojito.span <591, 595, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
!36 = @[fused[fused<mojito.span <585, 596, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
!37 = @[fused[fused<mojito.span <585, 596, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
!38 = @[fused[fused<mojito.span <591, 595, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <591, 595, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r4]]
!39 = @[fused[fused<mojito.span <585, 596, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0], fused<mojito.span <585, 596, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r5]]
!40 = @[fused[fused<mojito.span <585, 596, Absent>>["resolved_method_lent_receiver.mojo": line: 0, column: 0]]], []
