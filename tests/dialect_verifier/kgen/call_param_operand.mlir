builtin.module @main 
{
  ^block1v1():
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier RegisterPassable, mojito_symbol: builtin.string "RegisterPassable", params: builtin.type kgen.generator <[lit.trait <"RegisterPassable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"RegisterPassable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Movable"]>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier Sink, mojito_symbol: builtin.string "Sink", params: builtin.type kgen.generator <[lit.trait <"Sink">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"Sink", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <[]>]: <() -> ()>
    {
      ^block3v1():
        lit.fn () [] [builtin_sym_name: builtin.identifier __trait_dispatch_put_ov_Reg_Other_kw_by, mojito_symbol: builtin.string "__trait_dispatch.put$ov$Reg$Other$kw$by", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (kgen.none )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>, <"x", PosOrKw, NotVararg, Absent>, <"by", Kw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (kgen.none )>, sourceName: builtin.string "put", mojito_trait_fn: mojito.trait_fn <2>]: <() -> ()>
        {
          ^block4v1(v0: lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, v1: lit.struct <"Reg" []>, v2: lit.struct <"Other" []>):
            hlcf.unreachable () [] []: <() -> ()>
        }
    };
    lit.trait_decl () [] [builtin_sym_name: builtin.identifier TrivialRegisterPassable, mojito_symbol: builtin.string "TrivialRegisterPassable", params: builtin.type kgen.generator <[lit.trait <"TrivialRegisterPassable">], kgen.none , <[<"_Self", PosOrKw, NotVararg, Absent>] {}>, [Type<"TrivialRegisterPassable", 0, Absent, Absent>]>, immediateParents: kgen.trait_symbols <["Deinitable", "ImplicitlyCopyable", "Movable", "RegisterPassable"]>]: <() -> ()>
    {
      ^block5v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call_param_operand", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block6v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block7v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Reg.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block8v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block9v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block10v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block11v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block12v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block13v1():
            
        }
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Other, mojito_symbol: builtin.string "Other", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"call_param_operand", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block14v1():
        kgen.conformance () [] [traitSymbol: builtin.string "Copyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block15v1():
            kgen.witness () [] [mojito_symbol: builtin.string "__trait_dispatch.copy$ov$", value: builtin.string "Other.copy"]: <() -> ()>
        };
        kgen.conformance () [] [traitSymbol: builtin.string "ImplicitlyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block16v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Movable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block17v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "Deinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block18v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyCopyable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block19v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyMovable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block20v1():
            
        };
        kgen.conformance () [] [traitSymbol: builtin.string "IsTriviallyDeinitable", constraint: mojito.conditions <[Bool(true)]>]: <() -> ()>
        {
          ^block21v1():
            
        }
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier puts, mojito_symbol: builtin.string "puts", funcTypeGenerator: builtin.type kgen.generator <[lit.trait <"Sink">], kgen.func <builtin.function <(lit.ref <kgen.param <Binder<<"puts", 0, "S"> ["Sink"]; ; >>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (kgen.none )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain>>, <[<"s", PosOrKw, NotVararg, Absent>, <"x", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, <[<"S", PosOrKw, NotVararg, Absent>] {}>, [Type<"puts", 0, Absent, Absent>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <kgen.param <Binder<<"puts", 0, "S"> ["Sink"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Other" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"s", false>, <"x", false>, <"y", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block22v1(s0_v3: lit.ref <kgen.param <Binder<<"puts", 0, "S"> ["Sink"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s1_v4: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>, s2_v5: lit.ref <lit.struct <"Other" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        r0_v6 = mojito.ref_make (s0_v3) [] [mojito_place: mojito.place <Some(kgen.param <Binder<<"puts", 0, "S"> ["Sink"]; ; >>), Some(kgen.param <Binder<<"puts", 0, "S"> ["Sink"]; ; >>), Absent>]: <(lit.ref <kgen.param <Binder<<"puts", 0, "S"> ["Sink"]; ; >>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.ref <kgen.param <Binder<<"puts", 0, "S"> ["Sink"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>)> !1;
        r1_v7 = lit.ref_load (s1_v4) [] [mojito_place: mojito.place <Some(lit.struct <"Reg" []>), Some(lit.struct <"Reg" []>), Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !2;
        r2_v8 = lit.ref_load (s2_v5) [] [mojito_place: mojito.place <Some(lit.struct <"Other" []>), Some(lit.struct <"Other" []>), Absent>]: <(lit.ref <lit.struct <"Other" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Other" []>)> !3;
        r3_v9 = kgen.call_param (r0_v6, r1_v7, r2_v8) [] [callee: kgen.get_witness <kgen.param <Binder<<"puts", 0, "S"> ["Sink"]; ; >>, "Sink", "__trait_dispatch.put$ov$Reg$Other$kw$by" : kgen.generator <[], kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (kgen.none )>, <[Unspelled, Unspelled, Unspelled], <false, false>, <Default, [Plain, Plain, Plain], Plain>>, <[<"self", PosOrKw, NotVararg, Absent>, <"x", PosOrKw, NotVararg, Absent>, <"by", Kw, NotVararg, Absent>] {}>>, <[] {}>, []>>, mojito_call_param: mojito.call_param <true, false, Absent, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>, [], Absent, []>]: <(lit.ref <kgen.param <Binder<<"puts", 0, "S"> ["Sink"]; ; >>, Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>, Known(0)>, lit.struct <"Reg" []>, lit.struct <"Other" []>) -> (kgen.none )> !4;
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0, s1, s2]]
!1 = @[fused[fused<mojito.span <488, 489, Absent>>["call_param_operand.mojo": line: 22, column: 5], fused<mojito.span <488, 489, Some(0)>>["call_param_operand.mojo": line: 22, column: 5]]], [builtin_given_names = builtin.given_names [r0]]
!2 = @[fused[fused<mojito.span <494, 495, Absent>>["call_param_operand.mojo": line: 22, column: 11], fused<mojito.span <494, 495, Some(1)>>["call_param_operand.mojo": line: 22, column: 11]]], [builtin_given_names = builtin.given_names [r1]]
!3 = @[fused[fused<mojito.span <500, 501, Absent>>["call_param_operand.mojo": line: 22, column: 17], fused<mojito.span <500, 501, Some(2)>>["call_param_operand.mojo": line: 22, column: 17]]], [builtin_given_names = builtin.given_names [r2]]
!4 = @[fused[fused<mojito.span <488, 502, Absent>>["call_param_operand.mojo": line: 22, column: 10], fused<mojito.span <488, 502, Absent>>["call_param_operand.mojo": line: 22, column: 10]]], [builtin_given_names = builtin.given_names [r3]]
