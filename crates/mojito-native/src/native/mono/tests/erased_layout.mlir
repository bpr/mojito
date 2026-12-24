builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Arr, mojito_symbol: builtin.string "Arr", params: builtin.type kgen.generator <[kgen.simd <Known(1), Known(int)>], kgen.none , <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"Arr", 0>]>, canonicalTrait: builtin.type lit.trait <>, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"erased_layout", [], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        lit.struct_field () [] [name: builtin.string "v", type: builtin.type pop.array <Expr(<mojito.index  | Op<cast_to_builtin [<kgen.simd <Known(1), Known(int)> | DeclRef(<"Arr", 0, "n">)>]>>), kgen.simd <Known(1), Known(int)>>]: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier fa, mojito_symbol: builtin.string "fa", funcTypeGenerator: builtin.type kgen.generator <[kgen.simd <Known(1), Known(int)>], kgen.func <builtin.function <(lit.struct <"Arr" [Val(<kgen.simd <Known(1), Known(int)> | DeclRef(<"fa", 0, "n">)>)]>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"fa", 0>]>, inlineLevel: builtin.integer <4: i32>, functionType: builtin.type builtin.function <(kgen.pointer <lit.struct <"Arr" [Val(<kgen.simd <Known(1), Known(int)> | DeclRef(<"fa", 0, "n">)>)]>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>, mojito_body: mojito.body <Absent, [<"fa", 0>], [], [], []>]: <() -> ()>
    {
      ^block3v1(r0_v1: kgen.pointer <lit.struct <"Arr" [Val(<kgen.simd <Known(1), Known(int)> | DeclRef(<"fa", 0, "n">)>)]>, Known(0)>):
        r1_v2 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(3))>]: <() -> (kgen.simd <Known(1), Known(int)>)>;
        hlcf.return r1_v2
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>, mojito_body: mojito.body <Absent, [], [], [], []>]: <() -> ()>
    {
      ^block4v1():
        r0_v3 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Arr" [Val(<kgen.simd <Known(1), Known(int)> | Constant(Int(2))>)]>, Known(0)>)>;
        r1_v4 = mojito.pointer_convert (r0_v3) [] []: <(kgen.pointer <lit.struct <"Arr" [Val(<kgen.simd <Known(1), Known(int)> | Constant(Int(2))>)]>, Known(0)>) -> (lit.ref <lit.struct <"Arr" [Val(<kgen.simd <Known(1), Known(int)> | Constant(Int(2))>)]>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)>;
        r2_v5 = kgen.call (r1_v4) [] [callee: kgen.func_symbol <"fa", [Val(<kgen.simd <Known(1), Known(int)> | Constant(Int(2))>)] : kgen.generator <[kgen.simd <Known(1), Known(int)>], kgen.func <builtin.function <(lit.struct <"Arr" [Val(<kgen.simd <Known(1), Known(int)> | DeclRef(<"fa", 0, "n">)>)]>) -> (kgen.simd <Known(1), Known(int)>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>] {}>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"fa", 0>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.ref <lit.struct <"Arr" [Val(<kgen.simd <Known(1), Known(int)> | Constant(Int(2))>)]>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)>;
        hlcf.return 
    }
}
