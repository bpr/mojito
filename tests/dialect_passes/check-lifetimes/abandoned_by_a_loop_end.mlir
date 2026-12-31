builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier L, mojito_symbol: builtin.string "L", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Deinitable", "Movable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "close it", mojito_struct_decl: mojito.struct_decl <"loop_end", [[Bool(false)], [Bool(true)]], [], [<"close", false>], true, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "own", type: builtin.type lit.struct <"Own" []>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block3v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block4v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block5v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block6v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block7v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block8v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Steps___init__, mojito_symbol: builtin.string "Steps.__init__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Steps" []>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(s0_v0: lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Steps___iter__, mojito_symbol: builtin.string "Steps.__iter__", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Steps.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Steps.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, kgen.param_decl_ref <"Steps.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Steps.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Steps.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>, Known(0)>) -> (lit.struct <"Steps" []>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Steps.__iter__", 0>, Origin<"Steps.__iter__", 1, true, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Steps" []>)>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(s0_v1: lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !1:
        r0_v2 = kgen.call () [] [callee: kgen.func_symbol <"Steps.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Steps" []>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Steps" []>)> !2;
        hlcf.return r0_v2
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Steps___next__, mojito_symbol: builtin.string "Steps.__next__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"__module$std$iter$StopIteration" []>) -> (lit.struct <"Bool" []>)>, <[Mut, ByrefError], <true, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_body: mojito.body <Var(1), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block12v1(s0_v3: lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !3:
        s1_v4 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"__module$std$iter$StopIteration" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !4;
        r0_v5 = kgen.param_constant () [] [value: mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !5;
        hlcf.return r0_v5
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier loop_end, mojito_symbol: builtin.string "loop_end", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"L" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"l", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"l", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block13v1(s0_v6: lit.ref <lit.struct <"L" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !6:
        s1_v7 = lit.var_decl () [] [mojito_var: mojito.var <"$iter1", false>]: <() -> (lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !7;
        s2_v8 = lit.var_decl () [] [mojito_var: mojito.var <"$iterobj2", false>]: <() -> (lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !8;
        s3_v9 = lit.var_decl () [] [mojito_var: mojito.var <"$for9223372036854775866", false>]: <() -> (lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !9;
        s4_v10 = lit.var_decl () [] [mojito_var: mojito.var <"$yield4", false>]: <() -> (lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !10;
        s5_v11 = lit.var_decl () [] [mojito_var: mojito.var <"$try_error0", false>]: <() -> (lit.ref <lit.struct <"__module$std$iter$StopIteration" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !11;
        r0_v12 = kgen.call () [] [callee: kgen.func_symbol <"Steps.__init__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Steps" []>) -> (kgen.none )>, <[ByrefResult], <false, false>, <0, Default>>, <[<"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Steps" []>)> !12;
        lit.ref_store (r0_v12, s1_v7) [] [mojito_var_store: mojito.var_store <Absent, false>]: <(lit.struct <"Steps" []>, lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !13;
        r1_v13 = mojito.ref_make (s1_v7) [] [mojito_place: mojito.place <Some(lit.struct <"Steps" []>), Some(lit.struct <"Steps" []>), Absent>]: <(lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !14;
        r2_v14 = kgen.call (r1_v13) [] [callee: kgen.func_symbol <"Steps.__iter__", [Val(mojito.param <kgen.simd <Known(1), Known(bool)> | Constant(Simd<bool [Bool(false)]>)>), Origin<lit.origin_mutcast <mojito.local_origin <383> : lit.origin <Known(true)>> : lit.origin <Known(false)>>] : kgen.generator <[kgen.simd <Known(1), Known(bool)>, lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Steps.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Steps.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, kgen.param_decl_ref <"Steps.__iter__", 1, "$self_is_origin"> : lit.origin <Expr(lit.struct <["_mlir_value": kgen.param_decl_ref <"Steps.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Steps.__iter__", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>)>, Known(0)>) -> (lit.struct <"Steps" []>)>, <[Ref], <false, false>, <0, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, [Value<"Steps.__iter__", 0>, Origin<"Steps.__iter__", 1, true, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Steps" []>)> !15;
        lit.ref_store (r2_v14, s2_v8) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Steps" []>), false>]: <(lit.struct <"Steps" []>, lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !16;
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block14v1():
            mojito.var_declare (s5_v11) [] []: <(lit.ref <lit.struct <"__module$std$iter$StopIteration" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !17;
            lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Var(5)]>, mojito_loop_step: builtin.unit ]: <() -> ()>
            {
              ^block15v1():
                r3_v16 = mojito.ref_make (s2_v8) [] [mojito_place: mojito.place <Some(lit.struct <"Steps" []>), Some(lit.struct <"Steps" []>), Absent>]: <(lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !18;
                r5_v17, r4_v18 = kgen.call (r3_v16, s5_v11) [] [callee: kgen.func_symbol <"Steps.__next__", [] : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"__module$std$iter$StopIteration" []>) -> (lit.struct <"Bool" []>)>, <[Mut, ByrefError], <true, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Steps" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"__module$std$iter$StopIteration" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, lit.struct <"Bool" []>)> !19;
                hlcf.if (r5_v17) [] []: <(lit.struct <"Bool" []>) -> ()>
                {
                  ^block16v1():
                    lit.ownership_mark_initialized (s5_v11) [] [mojito_place: mojito.place <Some(lit.struct <"__module$std$iter$StopIteration" []>), Some(lit.struct <"__module$std$iter$StopIteration" []>), Absent>]: <(lit.ref <lit.struct <"__module$std$iter$StopIteration" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !20;
                    lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
                }
                
                {
                  ^block17v1():
                    hlcf.yield () [] []: <() -> ()>
                } !21;
                lit.ref_store (r4_v18, s4_v10) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Bool" []>), false>]: <(lit.struct <"Bool" []>, lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !22;
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block18v1():
                lit.try_yield () [] []: <() -> ()>
            }
            
            {
              ^block19v1():
                hlcf.unreachable () [] []: <() -> ()>
            }
            
            {
              ^block20v1():
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            } !23;
            r6_v15 = lit.load_consume (s4_v10) [] [mojito_var_use: mojito.var_use <Move, Absent>]: <(lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>)> !24;
            lit.ref_store (r6_v15, s3_v9) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Bool" []>), false>]: <(lit.struct <"Bool" []>, lit.ref <lit.struct <"Bool" []>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !25;
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        } !26;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s0]]
!2 = @[fused[fused<mojito.span <1194, 1200, Absent>>["loop_end.mojo": line: 46, column: 20], fused<mojito.span <1194, 1200, Absent>>["loop_end.mojo": line: 46, column: 20]]], [builtin_given_names = builtin.given_names [r0]]
!3 = [builtin_given_names = builtin.given_names [s0]]
!4 = [builtin_given_names = builtin.given_names [s1]]
!5 = @[fused[fused<mojito.span <1274, 1278, Absent>>["loop_end.mojo": line: 49, column: 16], fused<mojito.span <1274, 1278, Absent>>["loop_end.mojo": line: 49, column: 16]]], [builtin_given_names = builtin.given_names [r0]]
!6 = [builtin_given_names = builtin.given_names [s0]]
!7 = [builtin_given_names = builtin.given_names [s1]]
!8 = [builtin_given_names = builtin.given_names [s2]]
!9 = [builtin_given_names = builtin.given_names [s3]]
!10 = [builtin_given_names = builtin.given_names [s4]]
!11 = [builtin_given_names = builtin.given_names [s5]]
!12 = @[fused[fused<mojito.span <1348, 1355, Absent>>["loop_end.mojo": line: 57, column: 19], fused<mojito.span <1348, 1355, Absent>>["loop_end.mojo": line: 57, column: 19]]], [builtin_given_names = builtin.given_names [r0]]
!13 = @[fused[fused<mojito.span <1348, 1355, Absent>>["loop_end.mojo": line: 57, column: 19]]], []
!14 = @[fused[fused<mojito.span <0, 0, Absent>>[<in-memory>: line: 0, column: 0], fused<mojito.span <0, 0, Some(1)>>[<in-memory>: line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!15 = @[fused[fused<mojito.span <0, 0, Absent>>[<in-memory>: line: 0, column: 0], fused<mojito.span <0, 0, Some(2)>>[<in-memory>: line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!16 = @[fused[fused<mojito.span <1339, 1369, Absent>>["loop_end.mojo": line: 57, column: 5]]], []
!17 = @[fused[fused<mojito.span <1339, 1369, Absent>>["loop_end.mojo": line: 57, column: 5]]], []
!18 = @[fused[fused<mojito.span <1348, 1355, Absent>>["loop_end.mojo": line: 57, column: 19], fused<mojito.span <1348, 1355, Some(2)>>["loop_end.mojo": line: 57, column: 19]]], [builtin_given_names = builtin.given_names [r3]]
!19 = @[fused[fused<mojito.span <1348, 1355, Absent>>["loop_end.mojo": line: 57, column: 19], fused<mojito.span <1348, 1355, Absent>>["loop_end.mojo": line: 57, column: 19], fused<mojito.span <1348, 1355, Some(2)>>["loop_end.mojo": line: 57, column: 19]]], [builtin_given_names = builtin.given_names [r5, r4]]
!20 = @[fused[fused<mojito.span <1339, 1369, Absent>>["loop_end.mojo": line: 57, column: 5]]], []
!21 = @[fused[fused<mojito.span <1339, 1369, Absent>>["loop_end.mojo": line: 57, column: 5]]], []
!22 = @[fused[fused<mojito.span <1339, 1369, Absent>>["loop_end.mojo": line: 57, column: 5]]], []
!23 = @[fused[fused<mojito.span <1339, 1369, Absent>>["loop_end.mojo": line: 57, column: 5]]], []
!24 = @[fused[fused<mojito.span <0, 0, Absent>>[<in-memory>: line: 0, column: 0], fused<mojito.span <0, 0, Some(4)>>[<in-memory>: line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r6]]
!25 = @[fused[fused<mojito.span <1339, 1369, Absent>>["loop_end.mojo": line: 57, column: 5]]], []
!26 = @[fused[fused<mojito.span <1339, 1369, Absent>>["loop_end.mojo": line: 57, column: 5]]], []
