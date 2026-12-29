builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mark, mojito_symbol: builtin.string "Mark", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"generator_receiver", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Held, mojito_symbol: builtin.string "Held", params: builtin.type kgen.generator <[lit.trait <"AnyType">], kgen.none , <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"Held", 0, Absent, Absent>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"generator_receiver", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier Held_touch, mojito_symbol: builtin.string "Held.touch", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Held" [Ty(lit.struct <"Mark" []>)]>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.none )>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Held" [Ty(lit.struct <"Mark" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(s0_v0: lit.ref <lit.struct <"Held" [Ty(lit.struct <"Mark" []>)]>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
