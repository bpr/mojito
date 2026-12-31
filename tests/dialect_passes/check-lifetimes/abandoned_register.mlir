builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"Deinitable", "RegisterPassable">, convention: lit.type_convention <RegisterPassable>, linearTypeErrorMsg: builtin.string "free it", mojito_struct_decl: mojito.struct_decl <"abandoned_slot", [[Bool(false)], [Bool(true)]], [], [], true, [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "n", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>]: <() -> ()>;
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
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier make, mojito_symbol: builtin.string "make", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Reg" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (lit.struct <"Reg" []>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier borrow, mojito_symbol: builtin.string "borrow", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"r", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"r", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier register, mojito_symbol: builtin.string "register", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block10v1():
        r0_v0 = kgen.call () [] [callee: kgen.func_symbol <"make", [] : kgen.generator <[], kgen.func <builtin.function <() -> (lit.struct <"Reg" []>)>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (lit.struct <"Reg" []>)> !0;
        r1_v1 = kgen.call (r0_v0) [] [callee: kgen.func_symbol <"borrow", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <1, Default>>, <[<"r", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Reg" []>) -> (kgen.none )> !1;
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <954, 960, Absent>>["abandoned_slot.mojo": line: 45, column: 16], fused<mojito.span <954, 960, Absent>>["abandoned_slot.mojo": line: 45, column: 16]]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[fused<mojito.span <947, 961, Absent>>["abandoned_slot.mojo": line: 45, column: 11], fused<mojito.span <947, 961, Absent>>["abandoned_slot.mojo": line: 45, column: 11]]], [builtin_given_names = builtin.given_names [r1]]
