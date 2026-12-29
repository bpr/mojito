builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Token, mojito_symbol: builtin.string "Token", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"ImplicitlyCopyable", "RegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"slot_ends_once", [[Bool(true)], [Bool(true)]], [<"__copyinit__", "Token.__copyinit__">, <"__deinit__", "Token.__deinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mem, mojito_symbol: builtin.string "Mem", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"slot_ends_once", [[Bool(true)]], [<"__deinit__", "Mem.__deinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        lit.struct_field () [] [name: builtin.string "a", type: builtin.type lit.struct <"Token" []>]: <() -> ()>;
        lit.struct_field () [] [name: builtin.string "b", type: builtin.type lit.struct <"Token" []>]: <() -> ()>
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Token___deinit__, mojito_symbol: builtin.string "Token.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.param <SelfType>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Mem___deinit__, mojito_symbol: builtin.string "Mem.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier make_mem, mojito_symbol: builtin.string "make_mem", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Mem" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier look, mojito_symbol: builtin.string "look", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"m", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier risky, mojito_symbol: builtin.string "risky", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Token" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Token" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier handles, mojito_symbol: builtin.string "handles", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1():
        s0_v0 = lit.var_decl () [] [mojito_var: mojito.var <"m", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !0;
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"$try_error0", false>]: <() -> (lit.ref <lit.struct <"Token" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !1;
        s2_v2 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r1", false>]: <() -> (lit.ref <kgen.none , Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !2;
        r0_v3 = kgen.call () [] [callee: kgen.func_symbol <"make_mem", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Mem" []>)> !3;
        lit.ref_store (r0_v3, s0_v0) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), true>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !4;
        mojito.var_declare (s1_v1) [] []: <(lit.ref <lit.struct <"Token" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !5;
        lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Var(1)]>]: <() -> ()>
        {
          ^block5v1():
            mojito.destroy (s0_v0) [] [mojito_destructor: kgen.func_symbol <"Mem.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
            r2_v4, r1_v5 = kgen.call (s1_v1) [] [callee: kgen.func_symbol <"risky", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Token" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Token" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !6;
            hlcf.if (r2_v4) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block6v1():
                lit.ownership_mark_initialized (s1_v1) [] [mojito_place: mojito.place <Some(lit.struct <"Token" []>), Some(lit.struct <"Token" []>), Absent>]: <(lit.ref <lit.struct <"Token" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !7;
                lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
            }
            
            {
              ^block7v1():
                hlcf.yield () [] []: <() -> ()>
            } !8;
            lit.ref_store (r1_v5, s2_v2) [] [mojito_var_store: mojito.var_store <Some(kgen.none ), false>]: <(kgen.none , lit.ref <kgen.none , Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !9;
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block8v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block9v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block10v1():
            mojito.destroy (s0_v0) [] [mojito_destructor: kgen.func_symbol <"Mem.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
            lit.try_yield () [] []: <() -> ()>
        } !10;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = [builtin_given_names = builtin.given_names [s2]]
!3 = @[fused[fused<mojito.span <1683, 1693, Absent>>["slot_ends_once.mojo": line: 81, column: 21], fused<mojito.span <1683, 1693, Absent>>["slot_ends_once.mojo": line: 81, column: 21]]], [builtin_given_names = builtin.given_names [r0]]
!4 = @[fused[fused<mojito.span <1683, 1693, Absent>>["slot_ends_once.mojo": line: 81, column: 21]]], []
!5 = @[fused[fused<mojito.span <1694, 1759, Absent>>["slot_ends_once.mojo": line: 82, column: 1]]], []
!6 = @[fused[fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14], fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14], fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14]]], [builtin_given_names = builtin.given_names [r2, r1]]
!7 = @[fused[fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14]]], []
!8 = @[fused[fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14]]], []
!9 = @[fused[fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14]]], []
!10 = @[fused[fused<mojito.span <1694, 1759, Absent>>["slot_ends_once.mojo": line: 82, column: 1]]], []
