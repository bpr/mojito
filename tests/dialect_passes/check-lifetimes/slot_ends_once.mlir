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
    kgen.generator () [] [builtin_sym_name: builtin.identifier dies, mojito_symbol: builtin.string "dies", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1():
        s0_v0 = lit.var_decl () [] [mojito_var: mojito.var <"m", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !0;
        r0_v1 = kgen.call () [] [callee: kgen.func_symbol <"make_mem", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Mem" []>)> !1;
        lit.ref_store (r0_v1, s0_v0) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), true>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !2;
        r1_v2 = mojito.ref_make (s0_v0) [] [mojito_place: mojito.place <Some(lit.struct <"Mem" []>), Some(lit.struct <"Mem" []>), Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !3;
        r2_v3 = kgen.call (r1_v2) [] [callee: kgen.func_symbol <"look", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )> !4;
        mojito.destroy (s0_v0) [] [mojito_destructor: kgen.func_symbol <"Mem.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier loops, mojito_symbol: builtin.string "loops", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"c", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(s0_v4: lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !5:
        s1_v5 = lit.var_decl () [] [mojito_var: mojito.var <"m", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !6;
        r0_v6 = kgen.call () [] [callee: kgen.func_symbol <"make_mem", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Mem" []>)> !7;
        lit.ref_store (r0_v6, s1_v5) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), true>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !8;
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block6v1():
            r1_v7 = lit.ref_load (s0_v4) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !9;
            hlcf.if (r1_v7) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block7v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block8v1():
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            } !10;
            r2_v8 = mojito.ref_make (s1_v5) [] [mojito_place: mojito.place <Some(lit.struct <"Mem" []>), Some(lit.struct <"Mem" []>), Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !11;
            r3_v9 = kgen.call (r2_v8) [] [callee: kgen.func_symbol <"look", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )> !12;
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        } !13;
        mojito.destroy (s1_v5) [] [mojito_destructor: kgen.func_symbol <"Mem.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier matches, mojito_symbol: builtin.string "matches", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"c", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"c", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block9v1(s0_v10: lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !14:
        s1_v11 = lit.var_decl () [] [mojito_var: mojito.var <"m", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !15;
        s2_v12 = lit.var_decl () [] [mojito_var: mojito.var <"$match9223372036854775895", true>]: <() -> (lit.ref <lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !16;
        s3_v13 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r4", false>]: <() -> (lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !17;
        r0_v14 = kgen.call () [] [callee: kgen.func_symbol <"make_mem", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Mem" []>)> !18;
        lit.ref_store (r0_v14, s1_v11) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), true>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !19;
        r1_v15 = mojito.ref_make (s0_v10) [] [mojito_place: mojito.place <Some(lit.struct <"Bool" []>), Some(lit.struct <"Bool" []>), Absent>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>)> !20;
        lit.ref_store (r1_v15, s2_v12) [] [mojito_var_store: mojito.var_store <Some(lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>), false>]: <(lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>, lit.ref <lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !21;
        r2_v16 = mojito.loans_establish (s2_v12, s0_v10) [] [mojito_loans: mojito.loans <[<false, false, true, Some(lit.struct <"Bool" []>), Some(lit.struct <"Bool" []>), Absent, Absent>], Absent>]: <(lit.ref <lit.ref <lit.struct <"Bool" []>, Local(388) : lit.origin <Known(false)>, Known(0)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !22;
        hlcf.match () [] []: <() -> ()>
        {
          ^block10v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block11v1():
            r3_v17 = lit.ref_load (s0_v10) [] [mojito_place: mojito.place <Some(lit.struct <"Bool" []>), Some(lit.struct <"Bool" []>), Some(2)>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !23;
            r4_v18 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !24;
            lit.ref_store (r4_v18, s3_v13) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Bool" []>), false>]: <(lit.struct <"Bool" []>, lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !25;
            r5_v19 = lit.load_consume (s3_v13) [] [mojito_var_use: mojito.var_use <Forward, Absent>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !26;
            r6_v20 = pop.cmp (r3_v17, r5_v19) [] [pred: kgen.cmp_pred <Eq>]: <(lit.struct <"Bool" []>, lit.struct <"Bool" []>) -> (lit.struct <"Bool" []>)> !27;
            hlcf.if (r6_v20) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block12v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block13v1():
                hlcf.match_next () [] []: <() -> ()>
            } !28;
            r7_v21 = lit.ref_load (s0_v10) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Bool" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !29;
            hlcf.if (r7_v21) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block14v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block15v1():
                hlcf.match_next () [] []: <() -> ()>
            } !30;
            r8_v22 = mojito.ref_make (s1_v11) [] [mojito_place: mojito.place <Some(lit.struct <"Mem" []>), Some(lit.struct <"Mem" []>), Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !31;
            r9_v23 = kgen.call (r8_v22) [] [callee: kgen.func_symbol <"look", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )> !32;
            hlcf.match_complete () [] []: <() -> ()>
        }
        
        {
          ^block16v1():
            hlcf.match_complete () [] []: <() -> ()>
        } !33;
        mojito.destroy (s1_v11) [] [mojito_destructor: kgen.func_symbol <"Mem.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier handles, mojito_symbol: builtin.string "handles", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block17v1():
        s0_v24 = lit.var_decl () [] [mojito_var: mojito.var <"m", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !34;
        s1_v25 = lit.var_decl () [] [mojito_var: mojito.var <"$try_error0", false>]: <() -> (lit.ref <lit.struct <"Token" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !35;
        s2_v26 = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_r1", false>]: <() -> (lit.ref <kgen.none , Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !36;
        r0_v27 = kgen.call () [] [callee: kgen.func_symbol <"make_mem", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Mem" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Mem" []>)> !37;
        lit.ref_store (r0_v27, s0_v24) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), true>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !38;
        mojito.var_declare (s1_v25) [] []: <(lit.ref <lit.struct <"Token" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !39;
        lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Var(1)]>]: <() -> ()>
        {
          ^block18v1():
            r2_v28, r1_v29 = kgen.call (s1_v25) [] [callee: kgen.func_symbol <"risky", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Token" []>) -> (kgen.none )>, <[ByrefError], <true, false>, <0, Default>>, <[<"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Token" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, kgen.none )> !40;
            hlcf.if (r2_v28) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block19v1():
                lit.ownership_mark_initialized (s1_v25) [] [mojito_place: mojito.place <Some(lit.struct <"Token" []>), Some(lit.struct <"Token" []>), Absent>]: <(lit.ref <lit.struct <"Token" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !41;
                lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
            }
            
            {
              ^block20v1():
                hlcf.yield () [] []: <() -> ()>
            } !42;
            lit.ref_store (r1_v29, s2_v26) [] [mojito_var_store: mojito.var_store <Some(kgen.none ), false>]: <(kgen.none , lit.ref <kgen.none , Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !43;
            r3_v30 = mojito.ref_make (s0_v24) [] [mojito_place: mojito.place <Some(lit.struct <"Mem" []>), Some(lit.struct <"Mem" []>), Absent>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !44;
            r4_v31 = kgen.call (r3_v30) [] [callee: kgen.func_symbol <"look", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )> !45;
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block21v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block22v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block23v1():
            lit.try_yield () [] []: <() -> ()>
        } !46;
        mojito.destroy (s0_v24) [] [mojito_destructor: kgen.func_symbol <"Mem.__deinit__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <1351, 1361, Absent>>["slot_ends_once.mojo": line: 55, column: 21], fused<mojito.span <1351, 1361, Absent>>["slot_ends_once.mojo": line: 55, column: 21]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <1351, 1361, Absent>>["slot_ends_once.mojo": line: 55, column: 21]]], []
!3 = @[fused[fused<mojito.span <1371, 1372, Absent>>["slot_ends_once.mojo": line: 56, column: 10], fused<mojito.span <1371, 1372, Some(0)>>["slot_ends_once.mojo": line: 56, column: 10]]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[fused<mojito.span <1362, 1373, Absent>>["slot_ends_once.mojo": line: 56, column: 9], fused<mojito.span <1362, 1373, Absent>>["slot_ends_once.mojo": line: 56, column: 9]]], [builtin_given_names = builtin.given_names [r2]]
!5 = [builtin_given_names = builtin.given_names [s0]]
!6 = [builtin_given_names = builtin.given_names [s1]]
!7 = @[fused[fused<mojito.span <1408, 1418, Absent>>["slot_ends_once.mojo": line: 60, column: 21], fused<mojito.span <1408, 1418, Absent>>["slot_ends_once.mojo": line: 60, column: 21]]], [builtin_given_names = builtin.given_names [r0]]
!8 = @[fused[fused<mojito.span <1408, 1418, Absent>>["slot_ends_once.mojo": line: 60, column: 21]]], []
!9 = @[fused[fused<mojito.span <1429, 1430, Absent>>["slot_ends_once.mojo": line: 61, column: 11], fused<mojito.span <1429, 1430, Some(0)>>["slot_ends_once.mojo": line: 61, column: 11]]], [builtin_given_names = builtin.given_names [r1]]
!10 = @[fused[fused<mojito.span <1429, 1430, Absent>>["slot_ends_once.mojo": line: 61, column: 11]]], []
!11 = @[fused[fused<mojito.span <1445, 1446, Absent>>["slot_ends_once.mojo": line: 62, column: 14], fused<mojito.span <1445, 1446, Some(1)>>["slot_ends_once.mojo": line: 62, column: 14]]], [builtin_given_names = builtin.given_names [r2]]
!12 = @[fused[fused<mojito.span <1440, 1447, Absent>>["slot_ends_once.mojo": line: 62, column: 13], fused<mojito.span <1440, 1447, Absent>>["slot_ends_once.mojo": line: 62, column: 13]]], [builtin_given_names = builtin.given_names [r3]]
!13 = @[fused[fused<mojito.span <1419, 1447, Absent>>["slot_ends_once.mojo": line: 62, column: 13]]], []
!14 = [builtin_given_names = builtin.given_names [s0]]
!15 = [builtin_given_names = builtin.given_names [s1]]
!16 = [builtin_given_names = builtin.given_names [s2]]
!17 = [builtin_given_names = builtin.given_names [s3]]
!18 = @[fused[fused<mojito.span <1553, 1563, Absent>>["slot_ends_once.mojo": line: 72, column: 21], fused<mojito.span <1553, 1563, Absent>>["slot_ends_once.mojo": line: 72, column: 21]]], [builtin_given_names = builtin.given_names [r0]]
!19 = @[fused[fused<mojito.span <1553, 1563, Absent>>["slot_ends_once.mojo": line: 72, column: 21]]], []
!20 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1], fused<mojito.span <1564, 1653, Some(0)>>["slot_ends_once.mojo": line: 73, column: 1]]], [builtin_given_names = builtin.given_names [r1]]
!21 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1]]], []
!22 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1], fused<mojito.span <1564, 1653, Some(0)>>["slot_ends_once.mojo": line: 73, column: 1]]], [builtin_given_names = builtin.given_names [r2]]
!23 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1], fused<mojito.span <1564, 1653, Some(2)>>["slot_ends_once.mojo": line: 73, column: 1]]], [builtin_given_names = builtin.given_names [r3]]
!24 = @[fused[fused<mojito.span <1590, 1594, Absent>>["slot_ends_once.mojo": line: 74, column: 14], fused<mojito.span <1590, 1594, Absent>>["slot_ends_once.mojo": line: 74, column: 14]]], [builtin_given_names = builtin.given_names [r4]]
!25 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1]]], []
!26 = @[fused[fused<mojito.span <1590, 1594, Absent>>["slot_ends_once.mojo": line: 74, column: 14], fused<mojito.span <1590, 1594, Some(3)>>["slot_ends_once.mojo": line: 74, column: 14]]], [builtin_given_names = builtin.given_names [r5]]
!27 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1], fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1]]], [builtin_given_names = builtin.given_names [r6]]
!28 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1]]], []
!29 = @[fused[fused<mojito.span <1598, 1599, Absent>>["slot_ends_once.mojo": line: 74, column: 22], fused<mojito.span <1598, 1599, Some(0)>>["slot_ends_once.mojo": line: 74, column: 22]]], [builtin_given_names = builtin.given_names [r7]]
!30 = @[fused[fused<mojito.span <1598, 1599, Absent>>["slot_ends_once.mojo": line: 74, column: 22]]], []
!31 = @[fused[fused<mojito.span <1618, 1619, Absent>>["slot_ends_once.mojo": line: 75, column: 18], fused<mojito.span <1618, 1619, Some(1)>>["slot_ends_once.mojo": line: 75, column: 18]]], [builtin_given_names = builtin.given_names [r8]]
!32 = @[fused[fused<mojito.span <1613, 1620, Absent>>["slot_ends_once.mojo": line: 75, column: 17], fused<mojito.span <1613, 1620, Absent>>["slot_ends_once.mojo": line: 75, column: 17]]], [builtin_given_names = builtin.given_names [r9]]
!33 = @[fused[fused<mojito.span <1564, 1653, Absent>>["slot_ends_once.mojo": line: 73, column: 1]]], []
!34 = [builtin_given_names = builtin.given_names [s0]]
!35 = [builtin_given_names = builtin.given_names [s1]]
!36 = [builtin_given_names = builtin.given_names [s2]]
!37 = @[fused[fused<mojito.span <1683, 1693, Absent>>["slot_ends_once.mojo": line: 81, column: 21], fused<mojito.span <1683, 1693, Absent>>["slot_ends_once.mojo": line: 81, column: 21]]], [builtin_given_names = builtin.given_names [r0]]
!38 = @[fused[fused<mojito.span <1683, 1693, Absent>>["slot_ends_once.mojo": line: 81, column: 21]]], []
!39 = @[fused[fused<mojito.span <1694, 1759, Absent>>["slot_ends_once.mojo": line: 82, column: 1]]], []
!40 = @[fused[fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14], fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14], fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14]]], [builtin_given_names = builtin.given_names [r2, r1]]
!41 = @[fused[fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14]]], []
!42 = @[fused[fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14]]], []
!43 = @[fused[fused<mojito.span <1711, 1718, Absent>>["slot_ends_once.mojo": line: 83, column: 14]]], []
!44 = @[fused[fused<mojito.span <1732, 1733, Absent>>["slot_ends_once.mojo": line: 84, column: 14], fused<mojito.span <1732, 1733, Some(0)>>["slot_ends_once.mojo": line: 84, column: 14]]], [builtin_given_names = builtin.given_names [r3]]
!45 = @[fused[fused<mojito.span <1719, 1734, Absent>>["slot_ends_once.mojo": line: 84, column: 13], fused<mojito.span <1719, 1734, Absent>>["slot_ends_once.mojo": line: 84, column: 13]]], [builtin_given_names = builtin.given_names [r4]]
!46 = @[fused[fused<mojito.span <1694, 1759, Absent>>["slot_ends_once.mojo": line: 82, column: 1]]], []
