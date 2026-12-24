builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Box, mojito_symbol: builtin.string "Box", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"AnyType">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Other, mojito_symbol: builtin.string "Other", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"AnyType">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1():
        lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Absent]>]: <() -> ()>
        {
          ^block5v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block6v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block7v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block8v1():
            r0_v0 = kgen.call () [] [callee: kgen.func_symbol <"g", [Ty(lit.struct <"Box" []>)] : kgen.generator <[lit.trait <"AnyType">], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"g", 0, Absent, Absent>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (kgen.none )> !0;
            lit.try_yield () [] []: <() -> ()>
        };
        hlcf.return 
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier g, mojito_symbol: builtin.string "g", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"g", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0]]
