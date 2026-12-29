builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier bump_in_place, mojito_symbol: builtin.string "bump_in_place", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.none )>, <[Mut], <false, false>, <Default, [], Plain>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.simd <Known(1), Known(int)>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, <[Mut], <false, false>, <Default, [Plain], Plain>>, <[<"n", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r2_v0: kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) !0:
        r0_v1 = pop.load (r2_v0) [] []: <(kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> (kgen.simd <Known(1), Known(int)>)> !1;
        r1_v2 = pop.add (r0_v1, r0_v1) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int)>)> !2;
        pop.store (r1_v2, r2_v0) [] []: <(kgen.simd <Known(1), Known(int)>, kgen.pointer <kgen.simd <Known(1), Known(int)>, Known(0)>) -> ()> !3;
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <920, 921, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
!1 = @[fused[fused<mojito.span <938, 939, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <938, 939, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <938, 943, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <938, 943, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[fused<mojito.span <938, 943, Absent>>["cases.mojo": line: 0, column: 0]]], []
