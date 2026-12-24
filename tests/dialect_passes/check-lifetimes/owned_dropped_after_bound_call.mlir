builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Absorber, mojito_symbol: builtin.string "Absorber", params: builtin.type kgen.generator <[lit.trait <"Absorber">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Absorber", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block2v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_absorb_ov_Token, mojito_symbol: builtin.string "__trait_dispatch.absorb$ov$Token", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"Token" []>) -> (kgen.none )>, <[Unspelled, OwnedInMem], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>, <"t", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>, lit.struct <"Token" []>) -> (kgen.none )>, sourceName: builtin.string "absorb", mojito_trait_fn: mojito.trait_fn <1>]: <() -> ()>
        {
          ^block3v1(v0: kgen.param <SelfType>, v1: lit.struct <"Token" []>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Token, mojito_symbol: builtin.string "Token", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"ImplicitlyCopyable", "RegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"owned_ends_once", [[Bool(true)], [Bool(true)]], [<"__copyinit__", "Token.__copyinit__">, <"__deinit__", "Token.__deinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Token___deinit__, mojito_symbol: builtin.string "Token.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[DeinitMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier make, mojito_symbol: builtin.string "make", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Token" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Token" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier bound, mojito_symbol: builtin.string "bound", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Absorber">], kgen.func <builtin.function <(kgen.param <Binder<<"bound", 0, "T"> ["Absorber"]; ; >>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"s", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"bound", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <Binder<<"bound", 0, "T"> ["Absorber"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"s", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(s0_v2: lit.ref <kgen.param <Binder<<"bound", 0, "T"> ["Absorber"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r1_v3 = kgen.call () [] [callee: kgen.func_symbol <"make", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Token" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Token" []>)> !1;
        r0_v4 = mojito.ref_make (s0_v2) [] [mojito_place: mojito.place <Some(kgen.param <Binder<<"bound", 0, "T"> ["Absorber"]; ; >>), Some(kgen.param <Binder<<"bound", 0, "T"> ["Absorber"]; ; >>), Absent>]: <(lit.ref <kgen.param <Binder<<"bound", 0, "T"> ["Absorber"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"bound", 0, "T"> ["Absorber"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !2;
        r2_v5 = kgen.call_param (r0_v4, r1_v3) [] [callee: kgen.get_witness <kgen.param <Binder<<"bound", 0, "T"> ["Absorber"]; ; >>, "Absorber", "__trait_dispatch.absorb$ov$Token" : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>, lit.struct <"Token" []>) -> (kgen.none )>, <[Unspelled, OwnedInMem], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>, <"t", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call_param: mojito.call_param <true, false, Absent, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Binder<<"bound", 0, "T"> ["Absorber"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, lit.struct <"Token" []>) -> (kgen.none )> !3;
        mojito.drop_reg (r1_v3) [] [mojito_destructor: kgen.func_symbol <"Token.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[DeinitMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.struct <"Token" []>) -> ()>;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <1960, 1966, Absent>>["owned_ends_once.mojo": line: 89, column: 18], fused<mojito.span <1960, 1966, Absent>>["owned_ends_once.mojo": line: 89, column: 18]]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[fused<mojito.span <1951, 1952, Absent>>["owned_ends_once.mojo": line: 89, column: 5], fused<mojito.span <1951, 1952, Some(0)>>["owned_ends_once.mojo": line: 89, column: 5]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <1951, 1967, Absent>>["owned_ends_once.mojo": line: 89, column: 13], fused<mojito.span <1951, 1967, Absent>>["owned_ends_once.mojo": line: 89, column: 13]]], [builtin_given_names = builtin.given_names [r2]]
