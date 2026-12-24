builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Token, mojito_symbol: builtin.string "Token", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"ImplicitlyCopyable", "RegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"owned_ends_once", [[Bool(true)], [Bool(true)]], [<"__copyinit__", "Token.__copyinit__">, <"__deinit__", "Token.__deinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Token___deinit__, mojito_symbol: builtin.string "Token.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[DeinitMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier make, mojito_symbol: builtin.string "make", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Token" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Token" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier take, mojito_symbol: builtin.string "take", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Token" []>) -> (kgen.none )>, <[OwnedInMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"t", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Token" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"t", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier loops, mojito_symbol: builtin.string "loops", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"c", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1(s0_v0: lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r1_v1 = kgen.call () [] [callee: kgen.func_symbol <"make", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Token" []>)>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Token" []>)> !1;
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block4v1():
            r0_v2 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !2;
            hlcf.if (r0_v2) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block5v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block6v1():
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            } !3;
            r2_v3 = kgen.call (r1_v1) [] [callee: kgen.func_symbol <"take", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Token" []>) -> (kgen.none )>, <[OwnedInMem], <false, false>, <Default, [Plain], Plain, []>>, <[<"t", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Token" []>) -> (kgen.none )> !4;
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        } !5;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <1907, 1913, Absent>>["owned_ends_once.mojo": line: 85, column: 18], fused<mojito.span <1907, 1913, Absent>>["owned_ends_once.mojo": line: 85, column: 18]]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[fused<mojito.span <1891, 1892, Absent>>["owned_ends_once.mojo": line: 84, column: 11], fused<mojito.span <1891, 1892, Some(0)>>["owned_ends_once.mojo": line: 84, column: 11]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <1891, 1892, Absent>>["owned_ends_once.mojo": line: 84, column: 11]]], []
!4 = @[fused[fused<mojito.span <1902, 1914, Absent>>["owned_ends_once.mojo": line: 85, column: 13], fused<mojito.span <1902, 1914, Absent>>["owned_ends_once.mojo": line: 85, column: 13]]], [builtin_given_names = builtin.given_names [r2]]
!5 = @[fused[fused<mojito.span <1885, 1914, Absent>>["owned_ends_once.mojo": line: 85, column: 13]]], []
