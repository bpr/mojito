builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier fail, mojito_symbol: builtin.string "fail", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.never )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <1: i32>, functionType: builtin.type builtin.function <() -> (kgen.never )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1():
        hlcf.loop () [] [label: builtin.string "loop<0>"]: <() -> ()>
        {
          ^block3v1():
            r0_v0 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"Bool" []> | Constant(Bool(true))>]: <() -> (lit.struct <"Bool" []>)> !0;
            hlcf.if (r0_v0) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block4v1():
                hlcf.yield () [] []: <() -> ()>
            }
            
            {
              ^block5v1():
                hlcf.break () [] [label: builtin.string "loop<0>"]: <() -> ()>
            } !1;
            hlcf.continue () [] [label: builtin.string "loop<0>"]: <() -> ()>
        } !2;
        hlcf.unreachable () [] []: <() -> ()>
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier pick, mojito_symbol: builtin.string "pick", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <Default, [Plain], Plain, []>>, <[<"x", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Bool" []>) -> (lit.struct <"Bool" []>)>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1(r3_v1: lit.struct <"Bool" []>) !3:
        r4_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"Bool" []>, Known(0)>)> !4;
        pop.stack_alloc_lifetime_start (r4_v2) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()> !5;
        pop.store (r3_v1, r4_v2) [] []: <(lit.struct <"Bool" []>, kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> ()> !6;
        r0_v3 = pop.load (r4_v2) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !7;
        hlcf.if (r0_v3) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block7v1():
            r1_v5 = pop.load (r4_v2) [] []: <(kgen.pointer <lit.struct <"Bool" []>, Known(0)>) -> (lit.struct <"Bool" []>)> !8;
            hlcf.return r1_v5
        }
        
        {
          ^block8v1():
            hlcf.yield () [] []: <() -> ()>
        } !9;
        r2_v4 = kgen.call () [] [callee: kgen.func_symbol <"fail", [] : kgen.generator <[], kgen.func <builtin.function <() -> (kgen.never )>, <[], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <() -> (kgen.never )> !10;
        hlcf.unreachable () [] []: <() -> ()>
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <46, 50, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <46, 50, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[fused<mojito.span <46, 50, Absent>>["cases.mojo": line: 0, column: 0]]], []
!2 = @[fused[fused<mojito.span <40, 64, Absent>>["cases.mojo": line: 0, column: 0]]], []
!3 = @[fused[?]], [builtin_given_names = builtin.given_names [r3]]
!4 = @[name: "x", loc: (fused[fused<mojito.span <101, 102, Absent>>["cases.mojo": line: 0, column: 0], ?])], [builtin_given_names = builtin.given_names [r4]]
!5 = @[fused[fused<mojito.span <101, 102, Absent>>["cases.mojo": line: 0, column: 0]]], []
!6 = @[fused[fused<mojito.span <101, 102, Absent>>["cases.mojo": line: 0, column: 0]]], []
!7 = @[fused[fused<mojito.span <101, 102, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <101, 102, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!8 = @[fused[fused<mojito.span <119, 120, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <119, 120, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!9 = @[fused[fused<mojito.span <101, 102, Absent>>["cases.mojo": line: 0, column: 0]]], []
!10 = @[fused[fused<mojito.span <125, 131, Absent>>["cases.mojo": line: 0, column: 0], fused<mojito.span <125, 131, Absent>>["cases.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
