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
    kgen.generator () [] [builtin_sym_name: builtin.identifier loops, mojito_symbol: builtin.string "loops", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"c", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(s0_v0: lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"m", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = kgen.call () [] [callee: kgen.func_symbol <"make_mem", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Mem" []>)> !2;
        lit.ref_store (r0_v2, s1_v1) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), true>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !3;
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block5v1():
            r1_v3 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !4;
            hlcf.if (r1_v3) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block6v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block7v1():
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            } !5;
            r2_v4 = mojito.ref_make (s1_v1) [] [mojito_place: mojito.place <Some(lit.struct <"Mem" []>), Some(lit.struct <"Mem" []>), Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !6;
            r3_v5 = kgen.call (r2_v4) [] [callee: kgen.func_symbol <"look", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )> !7;
            mojito.destroy (s1_v1) [] [mojito_destructor: kgen.func_symbol <"Mem.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        } !8;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = @[fused[fused<mojito.span <1408, 1418, Absent>>["slot_ends_once.mojo": line: 60, column: 21], fused<mojito.span <1408, 1418, Absent>>["slot_ends_once.mojo": line: 60, column: 21]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <1408, 1418, Absent>>["slot_ends_once.mojo": line: 60, column: 21]]], []
!4 = @[fused[fused<mojito.span <1429, 1430, Absent>>["slot_ends_once.mojo": line: 61, column: 11], fused<mojito.span <1429, 1430, Some(0)>>["slot_ends_once.mojo": line: 61, column: 11]]], [builtin_given_names = builtin.given_names [r1]]
!5 = @[fused[fused<mojito.span <1429, 1430, Absent>>["slot_ends_once.mojo": line: 61, column: 11]]], []
!6 = @[fused[fused<mojito.span <1445, 1446, Absent>>["slot_ends_once.mojo": line: 62, column: 14], fused<mojito.span <1445, 1446, Some(1)>>["slot_ends_once.mojo": line: 62, column: 14]]], [builtin_given_names = builtin.given_names [r2]]
!7 = @[fused[fused<mojito.span <1440, 1447, Absent>>["slot_ends_once.mojo": line: 62, column: 13], fused<mojito.span <1440, 1447, Absent>>["slot_ends_once.mojo": line: 62, column: 13]]], [builtin_given_names = builtin.given_names [r3]]
!8 = @[fused[fused<mojito.span <1419, 1447, Absent>>["slot_ends_once.mojo": line: 62, column: 13]]], []
