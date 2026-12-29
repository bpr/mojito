builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mem, mojito_symbol: builtin.string "Mem", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"ImplicitlyCopyable", "Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"call_method_adapter", [[Bool(true)], [Bool(true)]], [<"__copyinit__", "Mem.__copyinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "x", type: builtin.type lit.struct <"SIMD" [Val(<lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(<lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Each, mojito_symbol: builtin.string "Each", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"call_method_adapter", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        lit.struct_field () [] [name: builtin.string "mem", type: builtin.type lit.struct <"Mem" []>]: <() -> ()>
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Mem___copyinit__, mojito_symbol: builtin.string "Mem.__copyinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Mem" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <Default, [Plain], Plain>>, <[<"copy", Kw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Mem" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"copy", false>, <"self", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Each___next__, mojito_symbol: builtin.string "Each.__next__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Field<Implicit<0, 0>, "mem"> : lit.origin <Known(false)>, Known(0)>)>, <[Unspelled], <false, true>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.ref <lit.struct <"Mem" []>, Field<Implicit<0, 0>, "mem"> : lit.origin <Known(false)>, Known(0)>)>, mojito_slots: mojito.slots <[<"self", false>]>, mojito_fn_decl: mojito.fn_decl <true, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier steps, mojito_symbol: builtin.string "steps", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Each" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Mem" []>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"each", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Each" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)>, mojito_slots: mojito.slots <[<"each", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(s0_v0: lit.ref <lit.struct <"Each" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v1 = mojito.ref_make (s0_v0) [] [mojito_place: mojito.place <Some(lit.struct <"Each" []>), Some(lit.struct <"Each" []>), Absent>]: <(lit.ref <lit.struct <"Each" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <lit.struct <"Each" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !1;
        r1_v2 = mojito.call_method (r0_v1) [] [mojito_method_call: mojito.method_call <"__next__", Some("Each.__next__"), false, CopyIteratorReference(Some("Mem.__copyinit__")), false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(lit.ref <lit.struct <"Each" []>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Mem" []>)> !2;
        hlcf.return r1_v2
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = @[fused[fused<mojito.span <718, 722, Absent>>["call_method_adapter.mojo": line: 29, column: 12], fused<mojito.span <718, 722, Some(0)>>["call_method_adapter.mojo": line: 29, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <718, 733, Absent>>["call_method_adapter.mojo": line: 29, column: 25], fused<mojito.span <718, 733, Absent>>["call_method_adapter.mojo": line: 29, column: 25]]], [builtin_given_names = builtin.given_names [r1]]
