builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>, <"x2", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Bool" []>, lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: lit.struct <"Bool" []>, r1_v1: lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, r2_v2: lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>):
        r3_v3 = hlcf.if (r0_v0) [] []: <(lit.struct <"Bool" []>) -> (lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)>
        {
          ^block3v1():
            hlcf.yield (r1_v1) [] []: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> ()>
        }
        
        {
          ^block4v1():
            hlcf.yield (r2_v2) [] []: <(lit.ref <kgen.simd <Known(1), Known(int)>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()>
        };
        hlcf.return 
    }
}
