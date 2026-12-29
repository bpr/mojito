builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"default", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Reg___init__, mojito_symbol: builtin.string "Reg.__init__", funcTypeGenerator: builtin.type kgen.generator <[pop.int_literal ], kgen.func <builtin.function <(lit.struct <"IntLiteral" [Val(<pop.int_literal  | DeclRef(<"Reg.__init__", 0, "$value_v">)>)]>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>] {}>>, <[<"$value_v", Inferred, NotVararg, Absent>] {}>, [Value<"Reg.__init__", 0>]>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"IntLiteral" [Val(<pop.int_literal  | DeclRef(<"Reg.__init__", 0, "$value_v">)>)]>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"v", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier peek, mojito_symbol: builtin.string "peek", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"w", PosOrKw, NotVararg, Argument(Construct<"Reg.__init__", Int("3"), Absent [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"w", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier main, mojito_symbol: builtin.string "main", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <() -> (kgen.none )>, <[], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <() -> (kgen.none )>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block3v1():
        r1_v0 = kgen.param_constant () [] [value: kgen.param_expr <lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]> | Constant(IntLiteral("3"))>]: <() -> (lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)> !0;
        r2_v1 = kgen.call (r1_v0) [] [callee: kgen.func_symbol <"Reg.__init__", [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)] : kgen.generator <[pop.int_literal ], kgen.func <builtin.function <(lit.struct <"IntLiteral" [Val(<pop.int_literal  | DeclRef(<"Reg.__init__", 0, "$value_v">)>)]>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"v", PosOrKw, NotVararg, Absent>] {}>>, <[<"$value_v", Inferred, NotVararg, Absent>] {}>, [Value<"Reg.__init__", 0>]>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"IntLiteral" [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]>) -> (lit.struct <"Reg" []>)> !1;
        r0_v2 = kgen.call (r2_v1) [] [callee: kgen.func_symbol <"peek", [] : kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (kgen.none )>, <[Unspelled], <false, false>, <0, Default>>, <[<"w", PosOrKw, NotVararg, Argument(Construct<"Reg.__init__", Int("3"), Absent [Val(<pop.int_literal  | Constant(PopIntLiteral("3"))>)]>)>] {}>>, <[] {}>, []>>, mojito_call: mojito.call <Absent, Absent, []>]: <(lit.struct <"Reg" []>) -> (kgen.none )> !2;
        hlcf.return 
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <358, 364, Absent>>["default.mojo": line: 17, column: 9], fused<mojito.span <358, 364, Absent>>["default.mojo": line: 17, column: 9]]], [builtin_given_names = builtin.given_names [r1]]
!1 = @[fused[fused<mojito.span <358, 364, Absent>>["default.mojo": line: 17, column: 9], fused<mojito.span <358, 364, Absent>>["default.mojo": line: 17, column: 9]]], [builtin_given_names = builtin.given_names [r2]]
!2 = @[fused[fused<mojito.span <358, 364, Absent>>["default.mojo": line: 17, column: 9], fused<mojito.span <358, 364, Absent>>["default.mojo": line: 17, column: 9]]], [builtin_given_names = builtin.given_names [r0]]
