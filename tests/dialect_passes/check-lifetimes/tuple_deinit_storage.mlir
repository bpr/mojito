builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Tuple, mojito_symbol: builtin.string "Tuple", params: builtin.type kgen.generator <[lit.trait <"Movable">, lit.struct <"TypeList" [Val(mojito.param <lit.meta <lit.trait <"Movable">> | Constant(Trait["Movable"])>), Val(kgen.param_decl_ref <"Tuple", 0, "Ts"> : kgen.param_list <lit.trait <"Movable">>)]>], kgen.none , <[<"Ts.values", Inferred, PackVararg, Absent>, <"*Ts", PosOrKw, PosVararg, Absent>] {}>, [Type<"Tuple", 0, Absent, Absent>, Value<"Tuple", 1>]>, canonicalTrait: builtin.type lit.trait <"Comparable", "Copyable", "Defaultable", "Equatable", "Hashable", "ImplicitlyCopyable", "Deinitable", "Movable", "RegisterPassable", "Sized", "Writable">, convention: lit.type_convention <MemoryOnly>, transparentWrapper: builtin.unit , linearTypeErrorMsg: builtin.string "Use `deinit_with()` to explicitly destroy a `Tuple` with non-`Deinitable` elements", mojito_struct_decl: mojito.struct_decl <"", [[And<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Comparable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Equatable">>], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Defaultable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Equatable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Hashable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">], [Bool(true)], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "RegisterPassable">], [Bool(true)], [Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Writable">]], [<"__deinit__", "Tuple.__deinit__">], [<"concat", false>, <"consume_elements", false>, <"deinit_with", false>, <"reverse", false>], true, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "storage", type: builtin.type kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>]: <() -> ()>;
        lit.alias_decl () [] [paramDecl: kgen.param_decl <<"Tuple", 0, "element_types"> : kgen.type >, value: builtin.type kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>]: <() -> ()>;
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">]>]: <() -> ()>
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
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">]>]: <() -> ()>
        {
          ^block6v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[And<Or<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Copyable">, Conforms<Values[Param(<"Tuple", 0, "Ts">)], "ImplicitlyCopyable">>, Trivial<Copyable, Type(kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>)>>]>]: <() -> ()>
        {
          ^block7v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[And<Bool(true), Trivial<Movable, Type(kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>)>>]>]: <() -> ()>
        {
          ^block8v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[And<Conforms<Values[Param(<"Tuple", 0, "Ts">)], "Deinitable">, Trivial<Deinitable, Type(kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>)>>]>]: <() -> ()>
        {
          ^block9v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Tuple___deinit__, mojito_symbol: builtin.string "Tuple.__deinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, true, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1(v0: lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>):
        hlcf.return 
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Tuple_end_storage, mojito_symbol: builtin.string "Tuple.end_storage", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[DeinitMem], <false, false>, <1, Default>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <2: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block11v1(v1: lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>):
        v2 = lit.ref_struct_ger (v1) [] [field: builtin.string "storage"]: <(lit.ref <lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>;
        lit.ownership_mark_destroyed (v2) [] [mojito_place: mojito.place <Some(lit.struct <"Tuple" [Ty(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>), Val(mojito.param <lit.struct <"TypeList" []> | Constant(Struct<"TypeList" []>)>)]>), Some(kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>), Absent>]: <(lit.ref <kgen.struct <(kgen.param <Binder<<"Tuple", 0, "*Ts"> ["Movable"]; ; >>)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        hlcf.return 
    }
}