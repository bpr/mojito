builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_Iterator, mojito_symbol: builtin.string "__module$std$iter$Iterator", params: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterator">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$iter$Iterator", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable", "Movable"]>]: <() -> ()>
    {
      ^block6v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___next___ov_, mojito_symbol: builtin.string "__trait_dispatch.__next__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, <[Mut], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, sourceName: builtin.string "__next__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block7v1(v4: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_bounds_ov_, mojito_symbol: builtin.string "__trait_dispatch.bounds$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>)]>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Tuple" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>), Ty(lit.struct <"Optional" [Ty(lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)]>)]>)>, sourceName: builtin.string "bounds", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block8v1(v5: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier __module_std_iter_StopIteration, mojito_symbol: builtin.string "__module$std$iter$StopIteration", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"std.iter", [[Bool(true)], [Bool(true)]], [], [], false, [<"write_to", 1>], [], []>]: <() -> ()>
    {
      ^block11v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier steps, mojito_symbol: builtin.string "steps", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"__module$std$iter$Iterator">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"__module$std$iter$StopIteration" []>) -> (kgen.param <Assoc<kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, "Element" []>>)>, <[Mut, ByrefError], <true, false>, <1, Default>>, <[<"it", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[<"I", PosOrKw, NotVararg, Absent>] {}>, [Type<"steps", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, "Element" []>>)>, mojito_slots: mojito.slots <[<"it", false>]>, mojito_body: mojito.body <Var(1), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block20v1(s0_v26: lit.ref <kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !23:
        s1_v27 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"__module$std$iter$StopIteration" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !24;
        r0_v28 = mojito.ref_make (s0_v26) [] [mojito_place: mojito.place <Some(kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>), Some(kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>), Absent>]: <(lit.ref <kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !25;
        r2_v29 = mojito.interiors_invalidate (s0_v26) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !26;
        r3_v30, r1_v31 = kgen.call_param (r0_v28, s1_v27) [] [callee: kgen.get_witness <kgen.type <kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>> : kgen.type , "__module$std$iter$Iterator", "__trait_dispatch.__next__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Assoc<kgen.param <SelfType>, "Element" []>>)>, <[Mut], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(Mut), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"__module$std$iter$StopIteration" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.param <Assoc<kgen.param <Binder<<"steps", 0, "I"> ["__module$std$iter$Iterator"]; ; >>, "Element" []>>)> !27;
        hlcf.if (r3_v30) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block21v1():
            lit.ownership_mark_initialized (s1_v27) [] [mojito_place: mojito.place <Some(lit.struct <"__module$std$iter$StopIteration" []>), Some(lit.struct <"__module$std$iter$StopIteration" []>), Absent>]: <(lit.ref <lit.struct <"__module$std$iter$StopIteration" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !28;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block22v1():
            hlcf.yield () [] []: <() -> ()>
        } !29;
        hlcf.return r1_v31
    }
}

outlined_attributes:
!23 = [builtin_given_names = builtin.given_names [s0]]
!24 = [builtin_given_names = builtin.given_names [s1]]
!25 = @[fused[fused<mojito.span <1039, 1041, Absent>>["call_param.mojo": line: 54, column: 12], fused<mojito.span <1039, 1041, Some(0)>>["call_param.mojo": line: 54, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!26 = @[fused[fused<mojito.span <1039, 1052, Absent>>["call_param.mojo": line: 54, column: 23], fused<mojito.span <1039, 1052, Some(0)>>["call_param.mojo": line: 54, column: 23]]], [builtin_given_names = builtin.given_names [r2]]
!27 = @[fused[fused<mojito.span <1039, 1052, Absent>>["call_param.mojo": line: 54, column: 23], fused<mojito.span <1039, 1052, Absent>>["call_param.mojo": line: 54, column: 23], fused<mojito.span <1039, 1052, Absent>>["call_param.mojo": line: 54, column: 23]]], [builtin_given_names = builtin.given_names [r3, r1]]
!28 = @[fused[fused<mojito.span <1039, 1052, Absent>>["call_param.mojo": line: 54, column: 23]]], []
!29 = @[fused[fused<mojito.span <1039, 1052, Absent>>["call_param.mojo": line: 54, column: 23]]], []
