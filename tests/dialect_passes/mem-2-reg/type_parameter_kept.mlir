builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier type_parameter_kept, mojito_symbol: builtin.string "type_parameter_kept", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Copyable">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"t", PosOrKw, NotVararg, Absent>] {}>>, <[<"T", PosOrKw, NotVararg, Absent>] {}>, [Type<"type_parameter_kept", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(kgen.pointer <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, Known(0)>) -> (kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r3_v0: kgen.pointer <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, Known(0)>) !0:
        r4_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, Known(0)>)> !1;
        r0_v2 = mojito.pointer_convert (r3_v0) [] []: <(kgen.pointer <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !2;
        r1_v3 = kgen.call_param (r0_v2) [] [callee: kgen.get_witness <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, "Copyable", "__trait_dispatch.copy$ov$" : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <SelfType>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call_param: mojito.call_param <true, false, Absent, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>) -> (kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>)> !3;
        pop.stack_alloc_lifetime_start (r4_v1) [] []: <(kgen.pointer <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, Known(0)>) -> ()>;
        pop.store (r1_v3, r4_v1) [] []: <(kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, kgen.pointer <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, Known(0)>) -> ()>;
        r5_v4 = pop.load (r4_v1) [] []: <(kgen.pointer <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, Known(0)>) -> (kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>)> !4;
        r2_v5 = mojito.value_move (r5_v4) [] []: <(kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>) -> (kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>)> !5;
        pop.stack_alloc_lifetime_end (r4_v1) [] []: <(kgen.pointer <kgen.param <Binder<<"type_parameter_kept", 0, "T"> ["Copyable"]; ; >>, Known(0)>) -> ()>;
        hlcf.return r2_v5
    }
}

outlined_attributes:
!0 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!1 = @[name: "u", loc: (fused[?, ?])], [builtin_given_names = builtin.given_names [r4]]
!2 = @[fused[?, fused<mojito.span <432, 433, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[?, fused<mojito.span <432, 440, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!4 = @[fused[?, ?]], [builtin_given_names = builtin.given_names [r5]]
!5 = @[fused[?, fused<mojito.span <452, 454, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
