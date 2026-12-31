builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Box, mojito_symbol: builtin.string "Box", params: builtin.type kgen.generator <[lit.trait <"Movable">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Box", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <"Deinitable", "Movable">, convention: lit.type_convention <MemoryOnly>, linearTypeErrorMsg: builtin.string "type 'Box' does not conditionally conform to 'Deinitable' for these parameters", mojito_struct_decl: mojito.struct_decl <"abandoned_slot", [[Conforms<Param(<"Box", 0, "T">), "Deinitable">], [Bool(true)]], [<"__deinit__", "Box.__deinit__">, <"__moveinit__", "Box.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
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
    kgen.generator () [] [builtin_sym_name: builtin.identifier unproven, mojito_symbol: builtin.string "unproven", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Movable">], kgen.func <builtin.function <(lit.ref <lit.struct <"Box" [Ty(kgen.param <Binder<<"unproven", 0, "T"> ["Movable"]; ; >>)]>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"b", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"unproven", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Box" [Ty(kgen.param <Binder<<"unproven", 0, "T"> ["Movable"]; ; >>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"b", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block9v1(s0_v0: lit.ref <lit.struct <"Box" [Ty(kgen.param <Binder<<"unproven", 0, "T"> ["Movable"]; ; >>)]>, lit.origin_union [] : lit.origin <Known(true)>, Known(0)>) !0:
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
