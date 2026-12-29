builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Shape, mojito_symbol: builtin.string "Shape", params: builtin.type kgen.generator <[lit.trait <"Shape">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Shape", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable"]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch___init___ov_, mojito_symbol: builtin.string "__trait_dispatch.__init__$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[ByrefResult], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, sourceName: builtin.string "__init__", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block3v1(v0: kgen.param <SelfType>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_join_ov_Self, mojito_symbol: builtin.string "__trait_dispatch.join$ov$Self", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Reg" []>)>, <[Mut, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>, <"other", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Reg" []>)>, sourceName: builtin.string "join", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block4v1(v1: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, v2: lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        };
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_touch_ov_, mojito_symbol: builtin.string "__trait_dispatch.touch$ov$", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, sourceName: builtin.string "touch", mojito_trait_fn: mojito.trait_fn <0>]: <() -> ()>
        {
          ^block5v1(v3: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call_param", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block9v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier joins, mojito_symbol: builtin.string "joins", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Shape">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Reg" []>)>, <[Mut, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"s", PosOrKw, NotVararg, Absent>, <"t", PosOrKw, NotVararg, Absent>] {}>>, <[<"S", PosOrKw, NotVararg, Absent>] {}>, [Type<"joins", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"s", false>, <"t", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block12v1(s0_v6: lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v7: lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v8 = mojito.ref_make (s0_v6) [] [mojito_place: mojito.place <Some(kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>), Some(kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>), Absent>]: <(lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !1;
        r1_v9 = mojito.ref_make (s1_v7) [] [mojito_place: mojito.place <Some(kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>), Some(kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>), Absent>]: <(lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !2;
        r3_v10 = mojito.interiors_invalidate (s0_v6) [] [mojito_invalidate: mojito.invalidate <[], false>]: <(lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !3;
        r2_v11 = kgen.call_param (r0_v8, r1_v9) [] [callee: kgen.get_witness <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, "Shape", "__trait_dispatch.join$ov$Self" : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <SelfType>, Implicit<0, 1> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>, <"other", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(Mut), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <kgen.param <Binder<<"joins", 0, "S"> ["Shape"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Reg" []>)> !4;
        hlcf.return r2_v11
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1]]
!1 = @[fused[fused<mojito.span <732, 733, Absent>>["call_param.mojo": line: 37, column: 12], fused<mojito.span <732, 733, Some(0)>>["call_param.mojo": line: 37, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <739, 740, Absent>>["call_param.mojo": line: 37, column: 19], fused<mojito.span <739, 740, Some(1)>>["call_param.mojo": line: 37, column: 19]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[fused<mojito.span <732, 741, Absent>>["call_param.mojo": line: 37, column: 18], fused<mojito.span <732, 741, Some(0)>>["call_param.mojo": line: 37, column: 18]]], [builtin_given_names = builtin.given_names [r3]]
!4 = @[fused[fused<mojito.span <732, 741, Absent>>["call_param.mojo": line: 37, column: 18], fused<mojito.span <732, 741, Absent>>["call_param.mojo": line: 37, column: 18]]], [builtin_given_names = builtin.given_names [r2]]
