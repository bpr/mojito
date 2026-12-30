builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Boolable, mojito_symbol: builtin.string "Boolable", params: builtin.type kgen.generator <[lit.trait <"Boolable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Boolable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Comparable, mojito_symbol: builtin.string "Comparable", params: builtin.type kgen.generator <[lit.trait <"Comparable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Comparable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Equatable"]>]: <() -> ()>
    {
      ^block3v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Defaultable, mojito_symbol: builtin.string "Defaultable", params: builtin.type kgen.generator <[lit.trait <"Defaultable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Defaultable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block4v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Equatable, mojito_symbol: builtin.string "Equatable", params: builtin.type kgen.generator <[lit.trait <"Equatable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Equatable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block5v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Floatable, mojito_symbol: builtin.string "Floatable", params: builtin.type kgen.generator <[lit.trait <"Floatable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Floatable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block6v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Hashable, mojito_symbol: builtin.string "Hashable", params: builtin.type kgen.generator <[lit.trait <"Hashable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Hashable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block7v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Intable, mojito_symbol: builtin.string "Intable", params: builtin.type kgen.generator <[lit.trait <"Intable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Intable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block8v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier RegisterPassable, mojito_symbol: builtin.string "RegisterPassable", params: builtin.type kgen.generator <[lit.trait <"RegisterPassable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"RegisterPassable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Movable"]>]: <() -> ()>
    {
      ^block9v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier TrivialRegisterPassable, mojito_symbol: builtin.string "TrivialRegisterPassable", params: builtin.type kgen.generator <[lit.trait <"TrivialRegisterPassable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"TrivialRegisterPassable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable", "ImplicitlyCopyable", "Movable", "RegisterPassable"]>]: <() -> ()>
    {
      ^block10v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Writable, mojito_symbol: builtin.string "Writable", params: builtin.type kgen.generator <[lit.trait <"Writable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Writable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block11v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_enum_like_EnumLike, mojito_symbol: builtin.string "__module$std$builtin$enum$like$EnumLike", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$enum$like$EnumLike">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$enum$like$EnumLike", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["__module$std$builtin$enum$like$SumType"]>]: <() -> ()>
    {
      ^block12v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier __module_std_builtin_enum_like_SumType, mojito_symbol: builtin.string "__module$std$builtin$enum$like$SumType", params: builtin.type kgen.generator <[lit.trait <"__module$std$builtin$enum$like$SumType">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"__module$std$builtin$enum$like$SumType", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block13v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mark, mojito_symbol: builtin.string "Mark", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"lifted_origin", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block14v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier View, mojito_symbol: builtin.string "View", params: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"View", 0, "mut"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"View", 0, "mut"> : lit.struct <"Bool" []>)>], kgen.none , <[<"mut", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"View", 0>, Origin<"View", 1, true, Absent>, Origin<"View", 2, false, Some(<"View", 1, "$_mlir_origin_o">)>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"lifted_origin", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block15v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Bool, mojito_symbol: builtin.string "Bool", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Boolable", "Comparable", "Defaultable", "__module$std$builtin$enum$like$EnumLike", "Floatable", "Hashable", "ImplicitlyCopyable", "Intable", "TrivialRegisterPassable", "Writable">, convention: lit.type_convention <RegisterPassable>, transparentWrapper: builtin.unit , mojito_struct_decl: mojito.struct_decl <"std.builtin.bool", [[Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)], [Bool(true)]], [], [], false, [], [<"__ne__", 1>, <"__gt__", 1>, <"__le__", 1>, <"__ge__", 1>, <"write_to", 1>, <"write_repr_to", 1>], [], []>]: <() -> ()>
    {
      ^block16v1():
        lit.struct_field () [] [name: builtin.string "_mlir_value", type: builtin.type kgen.simd <Known(1), Known(bool)>]: <() -> ()>
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier mark, mojito_symbol: builtin.string "mark", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.func <builtin.function <() -> (lit.struct <"Mark" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"mark", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Mark" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier _default_sized_k, mojito_symbol: builtin.string "$default$sized$k", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <() -> (lit.struct <"Mark" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"m", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"sized", 0>, Origin<"sized", 1, true, Absent>, Origin<"sized", 2, false, Some(<"sized", 1, "$_mlir_origin_o">)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Mark" []>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block17v1():
        r0_v0 = kgen.call () [] [callee: kgen.func_symbol <"mark", [Ty(lit.struct <"View" [Val(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"sized", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"sized", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>>]>)] : kgen.generator <[lit.trait <"AnyType">], kgen.func <builtin.function <() -> (lit.struct <"Mark" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"mark", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, [<Some("T"), false, Absent>]>]: <() -> (lit.struct <"Mark" []>)> !0;
        hlcf.return r0_v0
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier sized, mojito_symbol: builtin.string "sized", funcTypeGenerator: builtin.type kgen.generator <[lit.struct <"Bool" []>, lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>, lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>], kgen.func <builtin.function <(lit.ref <lit.struct <"View" [Val(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"sized", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"sized", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>>]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Mark" []>) -> (kgen.none )>, <[Unspelled, Unspelled], <false, false>, <1, Default>>, <[<"x", PosOrKw, NotVararg, Absent>, <"k", PosOrKw, NotVararg, Argument(Evaluate<"$default$sized$k" []>)>] {}>>, <[<"m", Inferred, NotVararg, Absent>, <"$_mlir_origin_o", Inferred, NotVararg, Absent>, <"o", PosOrKw, NotVararg, Absent>] {}>, [Value<"sized", 0>, Origin<"sized", 1, true, Absent>, Origin<"sized", 2, false, Some(<"sized", 1, "$_mlir_origin_o">)>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"View" [Val(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"sized", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"sized", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>, lit.struct <"Mark" []>) -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>, mojito_body: mojito.body <Absent, [], [], [], []>]: <() -> ()>
    {
      ^block18v1(r0_v1: kgen.pointer <lit.struct <"View" [Val(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>), Origin<kgen.param_decl_ref <"sized", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>>, Origin<kgen.param_decl_ref <"sized", 2, "o"> : lit.origin <Expr(kgen.param_decl_ref <"sized", 0, "m"> : lit.struct <"Bool" []>)>>]>, Known(0)>, r1_v2: lit.struct <"Mark" []>) !1:
        r2_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Mark" []>, Known(0)>)> !2;
        pop.stack_alloc_lifetime_start (r2_v3) [] []: <(kgen.pointer <lit.struct <"Mark" []>, Known(0)>) -> ()> !3;
        pop.store (r1_v2, r2_v3) [] []: <(lit.struct <"Mark" []>, kgen.pointer <lit.struct <"Mark" []>, Known(0)>) -> ()> !4;
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <608, 623, Absent>>["lifted_origin.mojo": line: 22, column: 38], fused<mojito.span <608, 623, Absent>>["lifted_origin.mojo": line: 22, column: 38]]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r0, r1]]
!2 = @[name: "k", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r2]]
!3 = @[fused[?]], []
!4 = @[fused[?]], []
