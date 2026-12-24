builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(builtin.integer i1, mojito.index , mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(builtin.integer i1, mojito.index , mojito.index ) -> (mojito.index )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain, []>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"x1", PosOrKw, NotVararg, Absent>, <"x2", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: builtin.integer i1, r1_v1: mojito.index , r2_v2: mojito.index ):
        r3_v3 = hlcf.if (r0_v0) [] []: <(builtin.integer i1) -> (mojito.index )>
        {
          ^block3v1():
            r4_v7 = index.add (r1_v1, r2_v2) [] []: <(mojito.index , mojito.index ) -> (mojito.index )> !0;
            hlcf.yield (r4_v7) [] []: <(mojito.index ) -> ()>
        }
        
        {
          ^block4v1():
            r5_v8 = index.add (r1_v1, r2_v2) [] []: <(mojito.index , mojito.index ) -> (mojito.index )>;
            hlcf.yield (r5_v8) [] []: <(mojito.index ) -> ()>
        } !1;
        r6_v4 = index.add (r1_v1, r2_v2) [] []: <(mojito.index , mojito.index ) -> (mojito.index )> !2;
        r7_v5 = index.add (r1_v1, r2_v2) [] []: <(mojito.index , mojito.index ) -> (mojito.index )> !3;
        r8_v6 = index.add (r1_v1, r2_v2) [] []: <(mojito.index , mojito.index ) -> (mojito.index )> !4;
        hlcf.return r6_v4
    }
}

outlined_attributes:
!0 = @[fused[callsite(name: "inner", loc: (fused<mojito.span <2, 2, Absent>>["/build/probe.mojo": line: 2, column: 1]) at fused<mojito.span <4, 4, Absent>>["/build/probe.mojo": line: 4, column: 1]), ?]], []
!1 = @[fused[fused<mojito.span <3, 3, Absent>>["/build/probe.mojo": line: 3, column: 1], ?]], []
!2 = @[fused[?, fused<mojito.span <5, 5, Absent>>["/build/probe.mojo": line: 5, column: 1]]], []
!3 = @[fused[callsite(name: "far", loc: (fused<mojito.span <7, 7, Absent>>["elsewhere.mojo": line: 0, column: 0]) at fused<mojito.span <8, 8, Absent>>["/build/probe.mojo": line: 8, column: 1]), ?]], []
!4 = @[fused[fused<mojito.span <9, 9, Absent>>["elsewhere.mojo": line: 0, column: 0], ?]], []
