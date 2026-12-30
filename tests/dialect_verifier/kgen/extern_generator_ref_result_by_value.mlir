builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mem, mojito_symbol: builtin.string "Mem", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"call", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        lit.struct_field () [] [name: builtin.string "reg", type: builtin.type lit.struct <"Reg" []>]: <() -> ()>
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier reference, mojito_symbol: builtin.string "reference", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Binder(1) : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, Known(0)>) -> (lit.struct <"Mem" []>)>, <[Ref], <false, true>, <0, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[<"$m_is_mut", Inferred, NotVararg, Absent>, <"$m_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"reference", 0>, Origin<"reference", 1, 1, true, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, Binder(1) : lit.origin <Expr(mojito.param <lit.struct <"Bool" []> | StructValue<["_mlir_value": kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>], mojito.param <lit.struct <"Bool" []> | Apply<"$scalar_from_storage" [kgen.param_decl_ref <"reference", 0, "$m_is_mut"> : kgen.simd <Known(1), Known(bool)>]>>>>)>, Known(0)>) -> (lit.struct <"Mem" []>)>, mojito_slots: mojito.slots <[<"m", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}
