builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.simd <Known(1), Known(int64)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int64)>) -> (kgen.simd <Known(1), Known(int64)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.simd <Known(1), Known(int64)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int64)>) -> (kgen.simd <Known(1), Known(int64)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: lit.ref <kgen.simd <Known(1), Known(int64)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, r1_v1: kgen.simd <Known(1), Known(int64)>):
        r2_v2 = pop.atomic_rmw (r0_v0, r1_v1) [] [bin_op: pop.bin_op <Add>, ordering: pop.atomic_ordering <SeqCst>]: <(lit.ref <kgen.simd <Known(1), Known(int64)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int64)>) -> (kgen.simd <Known(1), Known(int64)>)>;
        r3_v3 = pop.load (r0_v0) [] [ordering: pop.atomic_ordering <Acquire>]: <(lit.ref <kgen.simd <Known(1), Known(int64)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.simd <Known(1), Known(int64)>)>;
        pop.store (r1_v1, r0_v0) [] [ordering: pop.atomic_ordering <Release>]: <(kgen.simd <Known(1), Known(int64)>, lit.ref <kgen.simd <Known(1), Known(int64)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>;
        pop.fence () [] [ordering: pop.atomic_ordering <AcqRel>]: <() -> ()>;
        r4_v4 = pop.atomic_cmpxchg (r0_v0, r1_v1, r2_v2) [] [success_ordering: pop.atomic_ordering <SeqCst>, failure_ordering: pop.atomic_ordering <Monotonic>, weak: builtin.unit ]: <(lit.ref <kgen.simd <Known(1), Known(int64)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, kgen.simd <Known(1), Known(int64)>, kgen.simd <Known(1), Known(int64)>) -> (kgen.struct <(kgen.simd <Known(1), Known(int64)>, kgen.simd <Known(1), Known(bool)>)>)>;
        hlcf.return r3_v3
    }
}
