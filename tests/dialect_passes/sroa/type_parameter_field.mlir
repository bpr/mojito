builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier P, mojito_symbol: builtin.string "P", params: builtin.type kgen.generator <[lit.trait <"Copyable", "Deinitable">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"P", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Copyable", "Movable">, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)], [Bool(true)]], [<"__copyinit__", "P.__copyinit__">, <"__deinit__", "P.__deinit__">, <"__moveinit__", "P.__moveinit__">], [], false, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "x", type: builtin.type kgen.param <Binder<<"P", 0, "T"> ["Copyable", "Deinitable"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block6v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[And<Bool(true), Trivial<Copyable, Type(kgen.param <Binder<<"P", 0, "T"> ["Copyable", "Deinitable"]; ; >>)>>]>]: <() -> ()>
        {
          ^block7v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Bool(true), Trivial<Movable, Type(kgen.param <Binder<<"P", 0, "T"> ["Copyable", "Deinitable"]; ; >>)>>]>]: <() -> ()>
        {
          ^block8v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Bool(true), Trivial<Deinitable, Type(kgen.param <Binder<<"P", 0, "T"> ["Copyable", "Deinitable"]; ; >>)>>]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier kept, mojito_symbol: builtin.string "kept", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Copyable", "Deinitable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"kept", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, Known(0)>) -> (kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(r8_v0: kgen.pointer <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, Known(0)>) !0:
        r9_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"P" [Ty(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)]>, Known(0)>)> !1;
        r0_v2 = pop.load (r8_v0) [] []: <(kgen.pointer <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, Known(0)>) -> (kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)> !2;
        r10_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"P" [Ty(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)]>, Known(0)>)> !3;
        hlcf.loop () [] [label: builtin.string "inlined_cf_scope"]: <() -> ()>
        {
          ^block11v1():
            r6_v9 = mojito.pointer_convert (r8_v0) [] []: <(kgen.pointer <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !4;
            r7_v10 = kgen.call_param (r6_v9) [] [callee: kgen.get_witness <kgen.type <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>> : kgen.type , "Copyable", "__trait_dispatch.copy$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)> !5;
            r11_v11 = kgen.struct_gep (r10_v3) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"P" [Ty(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)]>, Known(0)>) -> (kgen.pointer <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, Known(0)>)> !6;
            pop.store (r7_v10, r11_v11) [] []: <(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, kgen.pointer <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, Known(0)>) -> ()>;
            hlcf.break () [] [label: builtin.string "inlined_cf_scope"]: <() -> ()>
        };
        r1_v4 = pop.load (r10_v3) [] []: <(kgen.pointer <lit.struct <"P" [Ty(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)]>, Known(0)>) -> (lit.struct <"P" [Ty(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)]>)> !7;
        pop.stack_alloc_lifetime_end (r10_v3) [] []: <(kgen.pointer <lit.struct <"P" [Ty(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)]>, Known(0)>) -> ()>;
        pop.stack_alloc_lifetime_start (r9_v1) [] []: <(kgen.pointer <lit.struct <"P" [Ty(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)]>, Known(0)>) -> ()>;
        pop.store (r1_v4, r9_v1) [] []: <(lit.struct <"P" [Ty(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)]>, kgen.pointer <lit.struct <"P" [Ty(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)]>, Known(0)>) -> ()>;
        r12_v5 = kgen.struct_gep (r9_v1) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"P" [Ty(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)]>, Known(0)>) -> (kgen.pointer <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, Known(0)>)> !8;
        r2_v6 = mojito.pointer_convert (r12_v5) [] []: <(kgen.pointer <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>)> !9;
        r3_v7 = kgen.call_param (r2_v6) [] [callee: kgen.get_witness <kgen.type <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>> : kgen.type , "Copyable", "__trait_dispatch.copy$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)> !10;
        hlcf.loop () [] [label: builtin.string "inlined_cf_scope"]: <() -> ()>
        {
          ^block12v1():
            r13_v12 = kgen.struct_gep (r9_v1) [] [index: builtin.integer <0: i64>]: <(kgen.pointer <lit.struct <"P" [Ty(kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>)]>, Known(0)>) -> (kgen.pointer <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, Known(0)>)> !11;
            r14_v13 = mojito.pointer_convert (r13_v12) [] []: <(kgen.pointer <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !12;
            r15_v14 = kgen.param_constant () [] [value: mojito.param <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]> | Constant(Int(0))>]: <() -> (lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>)> !13;
            r16_v15 = kgen.call_param (r14_v13) [] [callee: kgen.get_witness <kgen.type <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>> : kgen.type , "Deinitable", "__trait_dispatch.__deinit__$ov$"> : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_call_param: mojito.call_param <true, false, Absent, true, Some(DeinitMem), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Binder<<"kept", 0, "T"> ["Copyable", "Deinitable"]; ; >>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )> !14;
            hlcf.break () [] [label: builtin.string "inlined_cf_scope"]: <() -> ()>
        };
        r5_v8 = kgen.param_constant () [] [value: mojito.param <kgen.none  | Constant(None)>]: <() -> (kgen.none )> !15;
        hlcf.return r3_v7
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r8]]
!1 = @[name: "p", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r9]]
!2 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[name: "self$inline2", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r10]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r6]]
!5 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r7]]
!6 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r11]]
!7 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r1]]
!8 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r12]]
!9 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r2]]
!10 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r3]]
!11 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r13]]
!12 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r14]]
!13 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r15]]
!14 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r16]]
!15 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
