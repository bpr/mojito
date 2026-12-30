builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"return", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mem, mojito_symbol: builtin.string "Mem", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"return", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        lit.struct_field () [] [name: builtin.string "reg", type: builtin.type lit.struct <"Reg" []>]: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier value, mojito_symbol: builtin.string "value", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"x", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(s0_v0: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v1 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !1;
        hlcf.return r0_v1
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier reference, mojito_symbol: builtin.string "reference", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>>>)>], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Binder(1) : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>>>)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Field<Binder(1), "reg"> : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>>>)>, Known(0)>)>, <[Ref], <false, true>, <0, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[<"$m_is_mut", Inferred, NotVararg, Absent>, <"$m_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"reference", 0>, Origin<"reference", 1, 1, true, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Field<Binder(1), "reg"> : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>>>)>, Known(0)>)>, mojito_slots: mojito.slots <[<"m", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(s0_v2: lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !2:
        v3 = lit.ref_struct_ger (s0_v2) [] [field: builtin.string "reg"]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !3;
        r0_v4 = mojito.ref_make (v3) [] [mojito_place: mojito.place <Some(lit.struct <"Mem" []>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !4;
        hlcf.return r0_v4
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier nothing, mojito_symbol: builtin.string "nothing", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"x", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1(s0_v5: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !5:
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <375, 376, Absent>>["return.mojo": line: 19, column: 12], fused<mojito.span <375, 376, Some(0)>>["return.mojo": line: 19, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!2 = [builtin_given_names = builtin.given_names [s0]]
!3 = @[fused[fused<mojito.span <435, 440, Absent>>["return.mojo": line: 23, column: 12]]], []
!4 = @[fused[fused<mojito.span <435, 440, Absent>>["return.mojo": line: 23, column: 12], fused<mojito.span <435, 440, Some(0)>>["return.mojo": line: 23, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!5 = [builtin_given_names = builtin.given_names [s0]]
