builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"var_use", [[Bool(true)]], [], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mem, mojito_symbol: builtin.string "Mem", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"ImplicitlyCopyable", "Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"var_use", [[Bool(true)], [Bool(true)]], [<"__copyinit__", "Mem.__copyinit__">, <"__moveinit__", "Mem.__moveinit__">], [], false, [], [], []>]: <() -> ()>
    {
      ^block3v1():
        lit.struct_field () [] [name: builtin.string "x", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Mem___copyinit__, mojito_symbol: builtin.string "Mem.__copyinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Mem" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <1, Default>>, <[<"copy", Kw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Mem" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"copy", false>, <"self", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Mem___moveinit__, mojito_symbol: builtin.string "Mem.__moveinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Mem" []>) -> (kgen.none )>, <[DeinitMem, ByrefResult], <false, false>, <1, Default>>, <[<"move", Kw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Mem" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"move", false>, <"self", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier copies, mojito_symbol: builtin.string "copies", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Mem" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)>, mojito_slots: mojito.slots <[<"m", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(s0_v0: lit.ref <lit.struct <"Mem" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"n", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <BorrowShared, Some("Mem.__copyinit__")>]: <(lit.ref <lit.struct <"Mem" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)> !2;
        lit.ref_store (r0_v2, s1_v1) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), false>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !3;
        r1_v3 = lit.ref_load (s1_v1) [] [mojito_var_use: mojito.var_use <Copy, Some("Mem.__copyinit__")>]: <(lit.ref <lit.struct <"Mem" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)> !4;
        hlcf.return r1_v3
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = @[fused[fused<mojito.span <646, 647, Absent>>["var_use.mojo": line: 26, column: 13], fused<mojito.span <646, 647, Some(0)>>["var_use.mojo": line: 26, column: 13]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <646, 647, Absent>>["var_use.mojo": line: 26, column: 13]]], []
!4 = @[fused[fused<mojito.span <659, 660, Absent>>["var_use.mojo": line: 27, column: 12], fused<mojito.span <659, 660, Some(1)>>["var_use.mojo": line: 27, column: 12]]], [builtin_given_names = builtin.given_names [r1]]
