builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call_indirect", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Other, mojito_symbol: builtin.string "Other", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call_indirect", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier raising, mojito_symbol: builtin.string "raising", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <Thin, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, Unspelled, ByrefError], <true, false>, <Default, [Plain, Plain], Plain, []>>, <[<"f", PosOrKw, NotVararg, Absent>, <"x", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <Thin, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"f", false>, <"x", false>]>, mojito_body: mojito.body <Var(2), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block8v1(s0_v16: lit.ref <kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <Thin, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v17: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !13:
        s2_v18 = lit.var_decl () [] [mojito_var: mojito.var <"$error", false>]: <() -> (lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !14;
        r0_v19 = lit.ref_load (s0_v16) [] [mojito_var_use: mojito.var_use <BorrowShared, Absent>]: <(lit.ref <kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <Thin, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <Thin, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>)> !15;
        r1_v20 = lit.ref_load (s1_v17) [] [mojito_place: mojito.place <Some(lit.struct <"Reg" []>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !16;
        r3_v21, r2_v22 = kgen.call_indirect (r0_v19, r1_v20, s2_v18) [] [mojito_call_indirect: mojito.call_indirect <Some("__trait_dispatch.__call__$ov$Reg"), kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, Absent, []>]: <(kgen.func <builtin.function <(lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled, ByrefError], <true, false>, <Thin, [Plain], Plain, []>>, <[<"arg0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, lit.struct <"Reg" []>, lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Bool" []>, lit.struct <"Reg" []>)> !17;
        hlcf.if (r3_v21) [] []: <(lit.struct <"Bool" []>) -> ()>
        {
          ^block9v1():
            lit.ownership_mark_initialized (s2_v18) [] [mojito_place: mojito.place <Some(lit.struct <"Reg" []>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !18;
            lit.error_return () [] []: <() -> ()>
        }
        
        {
          ^block10v1():
            hlcf.yield () [] []: <() -> ()>
        } !19;
        hlcf.return r2_v22
    }
}

outlined_attributes:
!13 = [builtin_given_names = builtin.given_names [s0, s1]]
!14 = [builtin_given_names = builtin.given_names [s2]]
!15 = @[fused[fused<mojito.span <747, 751, Absent>>["call_indirect.mojo": line: 36, column: 13], fused<mojito.span <747, 751, Some(0)>>["call_indirect.mojo": line: 36, column: 13]]], [builtin_given_names = builtin.given_names [r0]]
!16 = @[fused[fused<mojito.span <749, 750, Absent>>["call_indirect.mojo": line: 36, column: 14], fused<mojito.span <749, 750, Some(1)>>["call_indirect.mojo": line: 36, column: 14]]], [builtin_given_names = builtin.given_names [r1]]
!17 = @[fused[fused<mojito.span <747, 751, Absent>>["call_indirect.mojo": line: 36, column: 13], fused<mojito.span <747, 751, Absent>>["call_indirect.mojo": line: 36, column: 13], fused<mojito.span <747, 751, Absent>>["call_indirect.mojo": line: 36, column: 13]]], [builtin_given_names = builtin.given_names [r3, r2]]
!18 = @[fused[fused<mojito.span <747, 751, Absent>>["call_indirect.mojo": line: 36, column: 13]]], []
!19 = @[fused[fused<mojito.span <747, 751, Absent>>["call_indirect.mojo": line: 36, column: 13]]], []
