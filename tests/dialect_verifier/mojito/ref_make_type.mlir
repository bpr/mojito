builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"access", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Other, mojito_symbol: builtin.string "Other", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"access", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Box, mojito_symbol: builtin.string "Box", params: builtin.type kgen.generator <[lit.trait <"TrivialRegisterPassable">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Box", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"access", [], [<"__deinit__", "Box.__deinit__">, <"__moveinit__", "Box.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        lit.struct_field () [] [name: builtin.string "value", type: builtin.type kgen.param <Binder<<"Box", 0, "T"> ["TrivialRegisterPassable"]; ; >>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "other", type: builtin.type lit.struct <"Other" []>]: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier binds, mojito_symbol: builtin.string "binds", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Mut, Unspelled], <false, false>, <1, Default>>, <[<"box", PosOrKw, NotVararg, Absent>, <"reg", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"box", false>, <"reg", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(s0_v0: lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, s1_v1: lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        s2_v2 = lit.var_decl () [] [mojito_var: mojito.var <"value", true>]: <() -> (lit.ref <lit.ref <lit.struct <"Other" []>, lit.origin_field <mojito.local_origin <392> : lit.origin <Known(true)>, "value"> : lit.origin <Known(true)>, Known(0)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        v3 = lit.ref_struct_ger (s0_v0) [] [field: builtin.string "value"]: <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !2;
        r0_v4 = mojito.ref_make (v3) [] [mojito_place: mojito.place <Some(lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Other" []>, lit.origin_field <mojito.local_origin <392> : lit.origin <Known(true)>, "value"> : lit.origin <Known(true)>, Known(0)>)> !3;
        lit.ref_store (r0_v4, s2_v2) [] [mojito_var_store: mojito.var_store <Some(lit.ref <lit.struct <"Other" []>, lit.origin_field <mojito.local_origin <392> : lit.origin <Known(true)>, "value"> : lit.origin <Known(true)>, Known(0)>), false>]: <(lit.ref <lit.struct <"Other" []>, lit.origin_field <mojito.local_origin <392> : lit.origin <Known(true)>, "value"> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.ref <lit.struct <"Other" []>, lit.origin_field <mojito.local_origin <392> : lit.origin <Known(true)>, "value"> : lit.origin <Known(true)>, Known(0)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !4;
        v5 = lit.ref_struct_ger (s0_v0) [] [field: builtin.string "value"]: <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !5;
        r1_v6 = mojito.loans_establish (s2_v2, v5) [] [mojito_loans: mojito.loans <[<true, false, true, Some(lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>), Some(lit.struct <"Reg" []>), Absent, Absent>], Absent>]: <(lit.ref <lit.ref <lit.struct <"Other" []>, lit.origin_field <mojito.local_origin <392> : lit.origin <Known(true)>, "value"> : lit.origin <Known(true)>, Known(0)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !6;
        r2_v7 = lit.ref_load (s1_v1) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !7;
        r3_v8 = mojito.interiors_invalidate (s0_v0, s2_v2) [] [mojito_invalidate: mojito.invalidate <[Field("value")], false>]: <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.ref <lit.struct <"Other" []>, lit.origin_field <mojito.local_origin <392> : lit.origin <Known(true)>, "value"> : lit.origin <Known(true)>, Known(0)>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !8;
        v9 = lit.ref_struct_ger (s0_v0) [] [field: builtin.string "value"]: <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !9;
        lit.ref_store (r2_v7, v9) [] [mojito_place: mojito.place <Some(lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>), Some(lit.struct <"Reg" []>), Some(2)>]: <(lit.struct <"Reg" []>, lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !10;
        v10 = lit.ref_struct_ger (s0_v0) [] [field: builtin.string "value"]: <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !11;
        r4_v11 = lit.ref_load (v10) [] [mojito_place: mojito.place <Some(lit.struct <"Box" [Ty(lit.struct <"Reg" []>)]>), Some(lit.struct <"Reg" []>), Some(2)>]: <(lit.ref <lit.struct <"Reg" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !12;
        r5_v12 = mojito.value_copy (r4_v11) [] []: <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)> !13;
        hlcf.return r5_v12
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1]]
!1 = [builtin_given_names = builtin.given_names [s2]]
!2 = @[fused[fused<mojito.span <1170, 1191, Absent>>["access.mojo": line: 57, column: 5]]], []
!3 = @[fused[fused<mojito.span <1170, 1191, Absent>>["access.mojo": line: 57, column: 5], fused<mojito.span <1170, 1191, Some(0)>>["access.mojo": line: 57, column: 5]]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[fused<mojito.span <1170, 1191, Absent>>["access.mojo": line: 57, column: 5]]], []
!5 = @[fused[fused<mojito.span <1170, 1191, Absent>>["access.mojo": line: 57, column: 5]]], []
!6 = @[fused[fused<mojito.span <1170, 1191, Absent>>["access.mojo": line: 57, column: 5], fused<mojito.span <1170, 1191, Some(0)>>["access.mojo": line: 57, column: 5]]], [builtin_given_names = builtin.given_names [r1]]
!7 = @[fused[fused<mojito.span <1204, 1207, Absent>>["access.mojo": line: 58, column: 13], fused<mojito.span <1204, 1207, Some(1)>>["access.mojo": line: 58, column: 13]]], [builtin_given_names = builtin.given_names [r2]]
!8 = @[fused[fused<mojito.span <1204, 1207, Absent>>["access.mojo": line: 58, column: 13], fused<mojito.span <1204, 1207, Some(0)>>["access.mojo": line: 58, column: 13]]], [builtin_given_names = builtin.given_names [r3]]
!9 = @[fused[fused<mojito.span <1204, 1207, Absent>>["access.mojo": line: 58, column: 13]]], []
!10 = @[fused[fused<mojito.span <1204, 1207, Absent>>["access.mojo": line: 58, column: 13]]], []
!11 = @[fused[fused<mojito.span <1219, 1224, Absent>>["access.mojo": line: 59, column: 12]]], []
!12 = @[fused[fused<mojito.span <1219, 1224, Absent>>["access.mojo": line: 59, column: 12], fused<mojito.span <1219, 1224, Some(2)>>["access.mojo": line: 59, column: 12]]], [builtin_given_names = builtin.given_names [r4]]
!13 = @[fused[fused<mojito.span <1219, 1224, Absent>>["access.mojo": line: 59, column: 12], fused<mojito.span <1219, 1224, Some(2)>>["access.mojo": line: 59, column: 12]]], [builtin_given_names = builtin.given_names [r5]]
