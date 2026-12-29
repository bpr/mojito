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
    kgen.generator () [] [builtin_sym_name: builtin.identifier matches, mojito_symbol: builtin.string "matches", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"c", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(s0_v0: lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"m", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !1;
        s2_v2 = lit.var_decl () [] [mojito_var: mojito.var <"$match9223372036854775895", true>]: <() -> (lit.ref <lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !2;
        s3_v3 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r4", false>]: <() -> (lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !3;
        r0_v4 = kgen.call () [] [callee: kgen.func_symbol <"make_mem", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Mem" []>)> !4;
        lit.ref_store (r0_v4, s1_v1) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), true>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !5;
        r1_v5 = mojito.ref_make (s0_v0) [] [mojito_place: mojito.place <Some(lit.struct <"Bool" []>), Some(lit.struct <"Bool" []>), Absent>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>)> !6;
        lit.ref_store (r1_v5, s2_v2) [] [mojito_var_store: mojito.var_store <Some(lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>), false>]: <(lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !7;
        r2_v6 = mojito.loans_establish (s2_v2, s0_v0) [] [mojito_loans: mojito.loans <[<false, false, true, Some(lit.struct <"Bool" []>), Some(lit.struct <"Bool" []>), Absent, Absent>], Absent>]: <(lit.ref <lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !8;
        hlcf.match () [] []: <() -> ()>
        {
          ^block5v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block6v1():
            r3_v7 = lit.ref_load (s0_v0) [] [mojito_place: mojito.place <Some(lit.struct <"Bool" []>), Some(lit.struct <"Bool" []>), Some(2)>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !9;
            r4_v8 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !10;
            lit.ref_store (r4_v8, s3_v3) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Bool" []>), false>]: <(lit.struct <"Bool" []>, lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !11;
            r5_v9 = lit.load_consume (s3_v3) [] [mojito_var_use: mojito.var_use <Forward, Absent>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !12;
            r6_v10 = pop.cmp (r3_v7, r5_v9) [] [pred: kgen.cmp_pred <Eq>]: <(lit.struct <"Bool" []>, lit.struct <"Bool" []>) -> (lit.struct <"Bool" []>)> !13;
            hlcf.if (r6_v10) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block7v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block8v1():
                hlcf.match_next () [] []: <() -> ()>
            } !14;
            r7_v11 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !15;
            hlcf.if (r7_v11) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block9v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block10v1():
                hlcf.match_next () [] []: <() -> ()>
            } !16;
            r8_v12 = mojito.ref_make (s1_v1) [] [mojito_place: mojito.place <Some(lit.struct <"Mem" []>), Some(lit.struct <"Mem" []>), Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !17;
            r9_v13 = kgen.call (r8_v12) [] [callee: kgen.func_symbol <"look", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )> !18;
            mojito.destroy (s1_v1) [] [mojito_destructor: kgen.func_symbol <"Mem.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
            hlcf.match_complete () [] []: <() -> ()>
        }
        
        {
          ^block11v1():
            hlcf.match_complete () [] []: <() -> ()>
        } !19;
        mojito.destroy (s1_v1) [] [mojito_destructor: kgen.func_symbol <"Mem.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = [builtin_given_names = builtin.given_names [s2]]
!3 = [builtin_given_names = builtin.given_names [s3]]
!4 = @[fused[fused<mojito.span <1553, 1563, Absent>>["slot_ends_once.mojo": line: 72, column: 21], fused<mojito.span <1553, 1563, Absent>>["slot_ends_once.mojo": line: 72, column: 21]]], [builtin_given_names = builtin.given_names [r0]]
!5 = @[fused[fused<mojito.span <1553, 1563, Absent>>["slot_ends_once.mojo": line: 72, column: 21]]], []
!6 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1], fused<mojito.span <1564, 1653, Some(0)>>["slot_ends_once.mojo": line: 73, column: 1]]], [builtin_given_names = builtin.given_names [r1]]
!7 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1]]], []
!8 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1], fused<mojito.span <1564, 1653, Some(0)>>["slot_ends_once.mojo": line: 73, column: 1]]], [builtin_given_names = builtin.given_names [r2]]
!9 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1], fused<mojito.span <1564, 1653, Some(2)>>["slot_ends_once.mojo": line: 73, column: 1]]], [builtin_given_names = builtin.given_names [r3]]
!10 = @[fused[fused<mojito.span <1590, 1594, Absent>>["slot_ends_once.mojo": line: 74, column: 14], fused<mojito.span <1590, 1594, Absent>>["slot_ends_once.mojo": line: 74, column: 14]]], [builtin_given_names = builtin.given_names [r4]]
!11 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1]]], []
!12 = @[fused[fused<mojito.span <1590, 1594, Absent>>["slot_ends_once.mojo": line: 74, column: 14], fused<mojito.span <1590, 1594, Some(3)>>["slot_ends_once.mojo": line: 74, column: 14]]], [builtin_given_names = builtin.given_names [r5]]
!13 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1], fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1]]], [builtin_given_names = builtin.given_names [r6]]
!14 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1]]], []
!15 = @[fused[fused<mojito.span <1598, 1599, Absent>>["slot_ends_once.mojo": line: 74, column: 22], fused<mojito.span <1598, 1599, Some(0)>>["slot_ends_once.mojo": line: 74, column: 22]]], [builtin_given_names = builtin.given_names [r7]]
!16 = @[fused[fused<mojito.span <1598, 1599, Absent>>["slot_ends_once.mojo": line: 74, column: 22]]], []
!17 = @[fused[fused<mojito.span <1618, 1619, Absent>>["slot_ends_once.mojo": line: 75, column: 18], fused<mojito.span <1618, 1619, Some(1)>>["slot_ends_once.mojo": line: 75, column: 18]]], [builtin_given_names = builtin.given_names [r8]]
!18 = @[fused[fused<mojito.span <1613, 1620, Absent>>["slot_ends_once.mojo": line: 75, column: 17], fused<mojito.span <1613, 1620, Absent>>["slot_ends_once.mojo": line: 75, column: 17]]], [builtin_given_names = builtin.given_names [r9]]
!19 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1]]], []
