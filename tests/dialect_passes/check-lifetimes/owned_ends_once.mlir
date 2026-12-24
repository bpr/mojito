builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Token, mojito_symbol: builtin.string "Token", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"ImplicitlyCopyable", "RegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"owned_ends_once", [[Bool(true)], [Bool(true)]], [<"__copyinit__", "Token.__copyinit__">, <"__deinit__", "Token.__deinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Token___deinit__, mojito_symbol: builtin.string "Token.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[DeinitMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier make, mojito_symbol: builtin.string "make", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Token" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Token" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier look, mojito_symbol: builtin.string "look", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Token" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"t", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Token" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"t", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier arms, mojito_symbol: builtin.string "arms", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"c", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(s0_v0: lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v1 = kgen.call () [] [callee: kgen.func_symbol <"make", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Token" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Token" []>)> !1;
        r1_v2 = kgen.call (r0_v1) [] [callee: kgen.func_symbol <"look", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Token" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"t", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Token" []>) -> (kgen.none )> !2;
        r2_v3 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !3;
        hlcf.if (r2_v3) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block4v1():
            mojito.drop_reg (r0_v1) [] [mojito_destructor: kgen.func_symbol <"Token.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[DeinitMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.struct <"Token" []>) -> ()>;
            hlcf.yield () [] []: <() -> ()>
        }
        
        {
          ^block5v1():
            mojito.drop_reg (r0_v1) [] [mojito_destructor: kgen.func_symbol <"Token.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[DeinitMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.struct <"Token" []>) -> ()>;
            hlcf.yield () [] []: <() -> ()>
        } !4;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <1828, 1834, Absent>>["owned_ends_once.mojo": line: 78, column: 14], fused<mojito.span <1828, 1834, Absent>>["owned_ends_once.mojo": line: 78, column: 14]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <1823, 1835, Absent>>["owned_ends_once.mojo": line: 78, column: 9], fused<mojito.span <1823, 1835, Absent>>["owned_ends_once.mojo": line: 78, column: 9]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[fused<mojito.span <1843, 1844, Absent>>["owned_ends_once.mojo": line: 79, column: 8], fused<mojito.span <1843, 1844, Some(0)>>["owned_ends_once.mojo": line: 79, column: 8]]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[fused<mojito.span <1843, 1844, Absent>>["owned_ends_once.mojo": line: 79, column: 8]]], []
