builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Box, mojito_symbol: builtin.string "Box", params: builtin.type kgen.generator <[lit.trait <"Movable">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Box", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Deinitable", "Movable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "type 'Box' does not conditionally conform to 'Deinitable' for these parameters", mojito_struct_decl: mojito.struct_decl <"deaths_proven_by_context", [[Conforms<Param(<"Box", 0, "T">), "Deinitable">], [Bool(true)]], [<"__deinit__", "Box.__deinit__">, <"__moveinit__", "Box.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type kgen.param <Binder<<"Box", 0, "T"> ["Movable"]; ; >>]: <() -> ()>;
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
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Param(<"Box", 0, "T">), "Deinitable">]>]: <() -> ()>
        {
          ^block6v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Bool(true), Trivial<Movable, Type(kgen.param <Binder<<"Box", 0, "T"> ["Movable"]; ; >>)>>]>]: <() -> ()>
        {
          ^block7v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Conforms<Param(<"Box", 0, "T">), "Deinitable">, Trivial<Deinitable, Type(kgen.param <Binder<<"Box", 0, "T"> ["Movable"]; ; >>)>>]>]: <() -> ()>
        {
          ^block8v1():
            
        }
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Box___deinit__, mojito_symbol: builtin.string "Box.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {<Function, Conforms<Param(<"Box", 0, "T">), "Deinitable">>}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <true, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier by_clause, mojito_symbol: builtin.string "by_clause", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Movable">], kgen.func <builtin.function <(lit.ref <lit.struct <"Box" [Ty(kgen.param <Binder<<"by_clause", 0, "T"> ["Movable"]; ; >>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"b", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {<Decl(0), Conforms<Param(<"by_clause", 0, "T">), "Deinitable">>}>, [Type<"by_clause", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Box" [Ty(kgen.param <Binder<<"by_clause", 0, "T"> ["Movable"]; ; >>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"b", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block9v1(s0_v0: lit.ref <lit.struct <"Box" [Ty(kgen.param <Binder<<"by_clause", 0, "T"> ["Movable"]; ; >>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier make, mojito_symbol: builtin.string "make", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Movable">], kgen.func <builtin.function <() -> (lit.struct <"Box" [Ty(kgen.param <Binder<<"make", 0, "T"> ["Movable"]; ; >>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"make", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Box" [Ty(kgen.param <Binder<<"make", 0, "T"> ["Movable"]; ; >>)]>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier by_arm, mojito_symbol: builtin.string "by_arm", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Movable">], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"by_arm", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1():
        s0_v1 = lit.var_decl () [] [mojito_var: mojito.var <"$discard_s0", false>]: <() -> (lit.ref <lit.struct <"Box" [Ty(kgen.param <Binder<<"by_arm", 0, "T"> ["Movable"]; ; >>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !1;
        hlcf.comptime_if () [] [conds: builtin.vec [kgen.type_conforms_to_trait <kgen.type <kgen.param <Binder<<"by_arm", 0, "T"> ["Movable"]; ; >>> : kgen.type , mojito.param <lit.meta <lit.trait <"Deinitable">> | Constant(Trait["Deinitable"])>>]]: <() -> ()>
        {
          ^block11v1():
            r0_v2 = kgen.call () [] [callee: kgen.func_symbol <"make", [Ty(kgen.param <Binder<<"by_arm", 0, "T"> ["Movable"]; ; >>)] : kgen.generator <[lit.trait <"Movable">], kgen.func <builtin.function <() -> (lit.struct <"Box" [Ty(kgen.param <Binder<<"make", 0, "T"> ["Movable"]; ; >>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"make", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, [<Some("T"), false, Absent>]>]: <() -> (lit.struct <"Box" [Ty(kgen.param <Binder<<"by_arm", 0, "T"> ["Movable"]; ; >>)]>)> !2;
            lit.ref_store (r0_v2, s0_v1) [] [mojito_var_store: mojito.var_store <Absent, false>]: <(lit.struct <"Box" [Ty(kgen.param <Binder<<"by_arm", 0, "T"> ["Movable"]; ; >>)]>, lit.ref <lit.struct <"Box" [Ty(kgen.param <Binder<<"by_arm", 0, "T"> ["Movable"]; ; >>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !3;
            hlcf.comptime_yield () [] []: <() -> ()>
        }
        
        {
          ^block12v1():
            hlcf.comptime_yield () [] []: <() -> ()>
        } !4;
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier by_assert, mojito_symbol: builtin.string "by_assert", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Movable">], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"by_assert", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_slots: mojito.slots <[]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block13v1():
        s0_v3 = lit.var_decl () [] [mojito_var: mojito.var <"b", false>]: <() -> (lit.ref <lit.struct <"Box" [Ty(kgen.param <Binder<<"by_assert", 0, "T"> ["Movable"]; ; >>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>)> !5;
        kgen.param_assert () [] [cond: kgen.type_conforms_to_trait <kgen.type <kgen.param <Binder<<"by_assert", 0, "T"> ["Movable"]; ; >>> : kgen.type , mojito.param <lit.meta <lit.trait <"Deinitable">> | Constant(Trait["Deinitable"])>>]: <() -> ()> !6;
        r0_v4 = kgen.call () [] [callee: kgen.func_symbol <"make", [Ty(kgen.param <Binder<<"by_assert", 0, "T"> ["Movable"]; ; >>)] : kgen.generator <[lit.trait <"Movable">], kgen.func <builtin.function <() -> (lit.struct <"Box" [Ty(kgen.param <Binder<<"make", 0, "T"> ["Movable"]; ; >>)]>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"make", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, [<Some("T"), false, Absent>]>]: <() -> (lit.struct <"Box" [Ty(kgen.param <Binder<<"by_assert", 0, "T"> ["Movable"]; ; >>)]>)> !7;
        lit.ref_store (r0_v4, s0_v3) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Box" [Ty(kgen.param <Binder<<"by_assert", 0, "T"> ["Movable"]; ; >>)]>), true>]: <(lit.struct <"Box" [Ty(kgen.param <Binder<<"by_assert", 0, "T"> ["Movable"]; ; >>)]>, lit.ref <lit.struct <"Box" [Ty(kgen.param <Binder<<"by_assert", 0, "T"> ["Movable"]; ; >>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> ()> !8;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s0]]
!2 = @[fused[fused<mojito.span <547, 556, Absent>>["deaths_proven_by_context.mojo": line: 20, column: 20], fused<mojito.span <547, 556, Absent>>["deaths_proven_by_context.mojo": line: 20, column: 20]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <547, 556, Absent>>["deaths_proven_by_context.mojo": line: 20, column: 20]]], []
!4 = @[fused[fused<mojito.span <495, 556, Absent>>["deaths_proven_by_context.mojo": line: 20, column: 20]]], []
!5 = [builtin_given_names = builtin.given_names [s0]]
!6 = @[fused[fused<mojito.span <592, 634, Absent>>["deaths_proven_by_context.mojo": line: 24, column: 32]]], []
!7 = @[fused[fused<mojito.span <647, 656, Absent>>["deaths_proven_by_context.mojo": line: 25, column: 20], fused<mojito.span <647, 656, Absent>>["deaths_proven_by_context.mojo": line: 25, column: 20]]], [builtin_given_names = builtin.given_names [r0]]
!8 = @[fused[fused<mojito.span <647, 656, Absent>>["deaths_proven_by_context.mojo": line: 25, column: 20]]], []
