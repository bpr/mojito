builtin.module @main 
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier lane_of_a_constant, mojito_symbol: builtin.string "lane_of_a_constant", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^bblane_of_a_constant_block2v1(r5_v0: kgen.simd <Known(4), Known(int32)>, r7_v1: kgen.simd <Known(1), Known(int32)>) !0:
        r1_v2 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(4), Known(int32)> | Constant(Simd<int32 [Int("5"), Int("6"), Int("7"), Int("8")]>)>]: <() -> (kgen.simd <Known(4), Known(int32)>)> !1;
        r2_v3 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !2;
        r3_v4 = pop.simd_extractelement (r1_v2, r2_v3) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int32)>)> !3;
        hlcf.return r3_v4
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier lane_out_of_range, mojito_symbol: builtin.string "lane_out_of_range", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^bblane_out_of_range_block3v1(r5_v5: kgen.simd <Known(4), Known(int32)>, r7_v6: kgen.simd <Known(1), Known(int32)>) !4:
        r1_v7 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(4), Known(int32)> | Constant(Simd<int32 [Int("5"), Int("6"), Int("7"), Int("8")]>)>]: <() -> (kgen.simd <Known(4), Known(int32)>)> !5;
        r2_v8 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(4))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !6;
        r3_v9 = pop.simd_extractelement (r1_v7, r2_v8) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int32)>)> !7;
        hlcf.return r3_v9
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier one_lane, mojito_symbol: builtin.string "one_lane", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^bbone_lane_block4v1(r5_v10: kgen.simd <Known(4), Known(int32)>, r7_v11: kgen.simd <Known(1), Known(int32)>) !8:
        r2_v12 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(0))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !9;
        r3_v13 = pop.simd_extractelement (r7_v11, r2_v12) [] []: <(kgen.simd <Known(1), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int32)>)> !10;
        hlcf.return r3_v13
    };
    kgen.func () [] [builtin_sym_name: builtin.identifier lane_of_an_argument, mojito_symbol: builtin.string "lane_of_an_argument", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [], Plain, []>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_declaration: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int32)>) -> (kgen.simd <Known(1), Known(int32)>)>, <[Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain], Plain, []>>, <[<"a", PosOrKw, NotVararg, Absent>, <"b", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^bblane_of_an_argument_block5v1(r5_v14: kgen.simd <Known(4), Known(int32)>, r7_v15: kgen.simd <Known(1), Known(int32)>) !11:
        r2_v16 = kgen.param_constant () [] [value: kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(2))>]: <() -> (kgen.simd <Known(1), Known(int)>)> !12;
        r3_v17 = pop.simd_extractelement (r5_v14, r2_v16) [] []: <(kgen.simd <Known(4), Known(int32)>, kgen.simd <Known(1), Known(int)>) -> (kgen.simd <Known(1), Known(int32)>)> !13;
        hlcf.return r3_v17
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r5, r7]]
!1 = [builtin_given_names = builtin.given_names [r1]]
!2 = [builtin_given_names = builtin.given_names [r2]]
!3 = [builtin_given_names = builtin.given_names [r3]]
!4 = [builtin_given_names = builtin.given_names [r5, r7]]
!5 = [builtin_given_names = builtin.given_names [r1]]
!6 = [builtin_given_names = builtin.given_names [r2]]
!7 = [builtin_given_names = builtin.given_names [r3]]
!8 = [builtin_given_names = builtin.given_names [r5, r7]]
!9 = [builtin_given_names = builtin.given_names [r2]]
!10 = [builtin_given_names = builtin.given_names [r3]]
!11 = [builtin_given_names = builtin.given_names [r5, r7]]
!12 = [builtin_given_names = builtin.given_names [r2]]
!13 = [builtin_given_names = builtin.given_names [r3]]
