builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Tuple, mojito_symbol: builtin.string "Tuple", params: builtin.type kgen.generator <[lit.trait <"Movable">, lit.struct <"TypeList" [Val(<lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>), Val(<kgen.param_list <lit.trait <"Movable">> | DeclRef(<"Tuple", 0, "Ts">)>)]>], kgen.none , <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Type<"Tuple", 0, Absent, Absent>, Value<"Tuple", 1>]>, canonicalTrait: builtin.type lit.trait <"AnyType">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "Use `deinit_with()` to explicitly destroy a `Tuple` with non-`Deinitable` elements", mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "storage", type: builtin.type kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>]: <() -> ()>
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier reached, mojito_symbol: builtin.string "reached", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1():
        v0 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(0))>, mojito_source_sites: mojito.source_sites <[<Some("std/debug.mojo"), 12, 15, At<2, 3, "/src/std/debug.mojo">>, <Some("probe.mojo"), 34, 37, At<4, 5, "/src/probe.mojo">>]>, mojito_inlined_frames: builtin.integer <1: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>;
        hlcf.return v0
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier at_its_outermost_frame, mojito_symbol: builtin.string "at_its_outermost_frame", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1():
        v1 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(1))>, mojito_source_sites: mojito.source_sites <[<Some("std/debug.mojo"), 12, 15, At<2, 3, "/src/std/debug.mojo">>, <Some("probe.mojo"), 34, 37, At<4, 5, "/src/probe.mojo">>]>, mojito_inlined_frames: builtin.integer <1: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>;
        hlcf.return v1
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier past_its_frames, mojito_symbol: builtin.string "past_its_frames", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1():
        v2 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(2))>, mojito_source_sites: mojito.source_sites <[<Some("std/debug.mojo"), 12, 15, At<2, 3, "/src/std/debug.mojo">>, <Some("probe.mojo"), 34, 37, At<4, 5, "/src/probe.mojo">>]>, mojito_inlined_frames: builtin.integer <1: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>;
        hlcf.return v2
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier not_inlined, mojito_symbol: builtin.string "not_inlined", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1():
        v3 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(0))>, mojito_source_sites: mojito.source_sites <[<Some("std/reflection/location.mojo"), 12, 15, At<2, 3, "/src/std/reflection/location.mojo">>]>, mojito_inlined_frames: builtin.integer <0: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)>;
        hlcf.return v3
    }
}