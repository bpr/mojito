builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"ref_struct_ger", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Other, mojito_symbol: builtin.string "Other", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"ref_struct_ger", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Box, mojito_symbol: builtin.string "Box", params: builtin.type kgen.generator <[lit.trait <"TrivialRegisterPassable">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Box", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"ref_struct_ger", [], [<"__deinit__", "Box.__deinit__">, <"__moveinit__", "Box.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        lit.struct_field () [] [name: builtin.string "value", type: builtin.type kgen.param <Binder<<"Box", 0, "T"> ["TrivialRegisterPassable"]; ; >>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "other", type: builtin.type lit.struct <"Other" []>]: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier field, mojito_symbol: builtin.string "field", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Other" []>)]>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"box", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Other" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"box", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(s0_v0: lit.ref <lit.struct <"Box" [Ty(lit.struct <"Other" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        v1 = lit.ref_struct_ger (s0_v0) [] [field: builtin.string "value"]: <(lit.ref <lit.struct <"Box" [Ty(lit.struct <"Other" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = lit.ref_load (v1) [] [mojito_place: mojito.place <Some(lit.struct <"Box" [Ty(lit.struct <"Other" []>)]>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !2;
        r1_v3 = mojito.value_copy (r0_v2) [] []: <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)> !3;
        hlcf.return r1_v3
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <967, 976, Absent>>["ref_struct_ger.mojo": line: 39, column: 12]]], []
!2 = @[fused[fused<mojito.span <967, 976, Absent>>["ref_struct_ger.mojo": line: 39, column: 12], fused<mojito.span <967, 976, Some(0)>>["ref_struct_ger.mojo": line: 39, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <967, 976, Absent>>["ref_struct_ger.mojo": line: 39, column: 12], fused<mojito.span <967, 976, Some(0)>>["ref_struct_ger.mojo": line: 39, column: 12]]], [builtin_given_names = builtin.given_names [r1]]
