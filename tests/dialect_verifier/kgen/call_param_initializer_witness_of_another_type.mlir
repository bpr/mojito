builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Shape, mojito_symbol: builtin.string "Shape", params: builtin.type kgen.generator <[lit.trait <"Shape">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Shape", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable"]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___init___ov_, mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, sourceName: builtin.string "__init__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block3v1(v0: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_join_ov_Self, mojito_symbol: builtin.string "__trait_dispatch.join$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Reg" []>)>, <[Mut, Unspelled], <false, false>, <2, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"other", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Reg" []>)>, sourceName: builtin.string "join", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block4v1(v1: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, v2: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_touch_ov_, mojito_symbol: builtin.string "__trait_dispatch.touch$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "touch", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block5v1(v3: lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call_param", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block9v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier builds, mojito_symbol: builtin.string "builds", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Shape">], kgen.func <builtin.function <() -> (kgen.param <Binder<<"builds", 0, "S"> ["Shape"]; ; >>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"S", PosOrKw, NotVararg, Absent>] {}>, [Type<"builds", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.param <Binder<<"builds", 0, "S"> ["Shape"]; ; >>)>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block18v1():
        s0_v19 = lit.var_decl () [] [mojito_var: mojito.var <"s", false>]: <() -> (lit.ref <kgen.param <Binder<<"builds", 0, "S"> ["Shape"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !15;
        r0_v20 = kgen.call_param () [] [callee: kgen.get_witness <mojito.param <kgen.type  | Constant(Type(lit.struct <"Reg" []>))>, "Shape", "__trait_dispatch.__init__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <false, false, Absent, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <() -> (kgen.param <Binder<<"builds", 0, "S"> ["Shape"]; ; >>)> !16;
        r1_v21 = mojito.interiors_invalidate (s0_v19) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <kgen.param <Binder<<"builds", 0, "S"> ["Shape"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !17;
        lit.ref_store (r0_v20, s0_v19) [] [mojito_var_store: mojito.var_store <Absent, false>]: <(kgen.param <Binder<<"builds", 0, "S"> ["Shape"]; ; >>, lit.ref <kgen.param <Binder<<"builds", 0, "S"> ["Shape"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !18;
        r2_v22 = lit.load_consume (s0_v19) [] [mojito_var_use: mojito.var_use <Forward, Absent>]: <(lit.ref <kgen.param <Binder<<"builds", 0, "S"> ["Shape"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.param <Binder<<"builds", 0, "S"> ["Shape"]; ; >>)> !19;
        hlcf.return r2_v22
    }
}

outlined_attributes:
!15 = [builtin_given_names = builtin.given_names [s0]]
!16 = @[fused[fused<mojito.span <895, 898, Absent>>["call_param.mojo": line: 46, column: 10], fused<mojito.span <895, 898, Absent>>["call_param.mojo": line: 46, column: 10]]], [builtin_given_names = builtin.given_names [r0]]
!17 = @[fused[fused<mojito.span <895, 898, Absent>>["call_param.mojo": line: 46, column: 10], fused<mojito.span <895, 898, Some(0)>>["call_param.mojo": line: 46, column: 10]]], [builtin_given_names = builtin.given_names [r1]]
!18 = @[fused[fused<mojito.span <895, 898, Absent>>["call_param.mojo": line: 46, column: 10]]], []
!19 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
