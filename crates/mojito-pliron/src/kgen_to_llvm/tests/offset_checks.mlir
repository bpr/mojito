builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <mojito.index , Known(0)>, kgen.simd <Known(1), Known(int)>, builtin.integer i1) -> (mojito.index )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <mojito.index , Known(0)>, kgen.simd <Known(1), Known(int)>, builtin.integer i1) -> (mojito.index )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>, <"x2", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: kgen.pointer <mojito.index , Known(0)>, r1_v1: kgen.simd <Known(1), Known(int)>, r2_v2: builtin.integer i1):
        r3_v3 = pop.offset (r0_v0, r1_v1) [] []: <(kgen.pointer <mojito.index , Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.pointer <mojito.index , Known(0)>)> !0;
        r4_v4 = pop.load (r3_v3) [] []: <(kgen.pointer <mojito.index , Known(0)>) -> (mojito.index )> !1;
        r7_v5 = hlcf.if (r2_v2) [] []: <(builtin.integer i1) -> (mojito.index )>
        {
          ^block3v1():
            r5_v6 = pop.offset (r0_v0, r1_v1) [] []: <(kgen.pointer <mojito.index , Known(0)>, kgen.simd <Known(1), Known(int)>) -> (kgen.pointer <mojito.index , Known(0)>)> !2;
            r6_v7 = pop.load (r5_v6) [] []: <(kgen.pointer <mojito.index , Known(0)>) -> (mojito.index )> !3;
            hlcf.yield (r6_v7) [] []: <(mojito.index ) -> ()>
        }
        
        {
          ^block4v1():
            hlcf.yield (r4_v4) [] []: <(mojito.index ) -> ()>
        } !4;
        hlcf.return r7_v5
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <2, 2, Absent>>["probe.mojo": line: 2, column: 1], ?]], []
!1 = @[fused[fused<mojito.span <2, 2, Absent>>["probe.mojo": line: 2, column: 1], ?]], []
!2 = @[fused[fused<mojito.span <3, 3, Absent>>["probe.mojo": line: 3, column: 1], ?]], []
!3 = @[fused[fused<mojito.span <3, 3, Absent>>["probe.mojo": line: 3, column: 1], ?]], []
!4 = @[fused[fused<mojito.span <3, 3, Absent>>["probe.mojo": line: 3, column: 1], ?]], []
