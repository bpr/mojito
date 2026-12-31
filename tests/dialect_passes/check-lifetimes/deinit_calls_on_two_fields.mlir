builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Pair, mojito_symbol: builtin.string "Pair", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Deinitable", "Movable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "finish it", mojito_struct_decl: mojito.struct_decl <"two_parts", [[Bool(false)], [Bool(true)]], [], [], true, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "a", type: builtin.type lit.struct <"L" []>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "b", type: builtin.type lit.struct <"L" []>]: <() -> ()>;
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
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[]>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier L_close, mojito_symbol: builtin.string "L.close", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(s0_v0: lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier two_parts, mojito_symbol: builtin.string "two_parts", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Pair" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"pair", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Pair" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"pair", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(s0_v1: lit.ref <lit.struct <"Pair" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !1:
        v2 = lit.ref_struct_ger (s0_v1) [] [field: builtin.string "a"]: <(lit.ref <lit.struct <"Pair" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !2;
        r0_v3 = mojito.ref_make (v2) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(lit.struct <"L" []>), Absent>]: <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !3;
        r1_v4 = kgen.call (r0_v3) [] [callee: kgen.func_symbol <"L.close", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !4;
        v5 = lit.ref_struct_ger (s0_v1) [] [field: builtin.string "b"]: <(lit.ref <lit.struct <"Pair" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !5;
        r2_v6 = mojito.ref_make (v5) [] [mojito_place: mojito.place <Some(lit.struct <"Pair" []>), Some(lit.struct <"L" []>), Absent>]: <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !6;
        r3_v7 = kgen.call (r2_v6) [] [callee: kgen.func_symbol <"L.close", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !7;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s0]]
!2 = @[fused[fused<mojito.span <1356, 1362, Absent>>["two_parts.mojo": line: 57, column: 5]]], []
!3 = @[fused[fused<mojito.span <1356, 1362, Absent>>["two_parts.mojo": line: 57, column: 5], fused<mojito.span <1356, 1362, Some(0)>>["two_parts.mojo": line: 57, column: 5]]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[fused<mojito.span <1356, 1371, Absent>>["two_parts.mojo": line: 57, column: 18], fused<mojito.span <1356, 1371, Absent>>["two_parts.mojo": line: 57, column: 18]]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[fused<mojito.span <1372, 1382, Absent>>["two_parts.mojo": line: 58, column: 1]]], []
!6 = @[fused[fused<mojito.span <1372, 1382, Absent>>["two_parts.mojo": line: 58, column: 1], fused<mojito.span <1372, 1382, Some(0)>>["two_parts.mojo": line: 58, column: 1]]], [builtin_given_names = builtin.given_names [r2]]
!7 = @[fused[fused<mojito.span <1372, 1391, Absent>>["two_parts.mojo": line: 58, column: 18], fused<mojito.span <1372, 1391, Absent>>["two_parts.mojo": line: 58, column: 18]]], [builtin_given_names = builtin.given_names [r3]]
