builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Tuple, mojito_symbol: builtin.string "Tuple", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"probe", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier one_site, mojito_symbol: builtin.string "one_site", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1():
        r0_v0 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(0))>, mojito_source_sites: mojito.source_sites <[<Some("probe.mojo"), 10, 13, Unplaced>]>, mojito_inlined_frames: builtin.integer <0: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !0;
        r1_v1 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(0))>, mojito_source_sites: mojito.source_sites <[<Some("probe.mojo"), 10, 13, Unplaced>]>, mojito_inlined_frames: builtin.integer <0: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !1;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier two_sites, mojito_symbol: builtin.string "two_sites", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1():
        r0_v2 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(0))>, mojito_source_sites: mojito.source_sites <[<Some("probe.mojo"), 10, 13, Unplaced>]>, mojito_inlined_frames: builtin.integer <0: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !2;
        r1_v3 = kgen.source_loc () [] [inlineCount: kgen.param_expr <mojito.index  | Constant(Index(0))>, mojito_source_sites: mojito.source_sites <[<Some("probe.mojo"), 40, 43, Unplaced>]>, mojito_inlined_frames: builtin.integer <0: i64>]: <() -> (lit.struct <"Tuple" [Ty(mojito.index ), Ty(mojito.index ), Ty(kgen.string )]>)> !3;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0]]
!1 = [builtin_given_names = builtin.given_names [r1]]
!2 = [builtin_given_names = builtin.given_names [r0]]
!3 = [builtin_given_names = builtin.given_names [r1]]
