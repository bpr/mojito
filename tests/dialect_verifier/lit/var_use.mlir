builtin.module @main 
{
  ^block1v1():
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Reg, mojito_symbol: builtin.string "Reg", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"TrivialRegisterPassable">, convention: lit.type_convention <RegisterPassable>, mojito_struct_decl: mojito.struct_decl <"var_use", [[Bool(true)]], [], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block2v1():
        
    };
    lit.struct_decl () [] [builtin_sym_name: builtin.identifier Mem, mojito_symbol: builtin.string "Mem", params: builtin.type kgen.generator <[], kgen.none , <[] {}>, []>, canonicalTrait: builtin.type lit.trait <"ImplicitlyCopyable", "Movable">, convention: lit.type_convention <MemoryOnly>, mojito_struct_decl: mojito.struct_decl <"var_use", [[Bool(true)], [Bool(true)]], [<"__copyinit__", "Mem.__copyinit__">, <"__moveinit__", "Mem.__moveinit__">], [], false, [], [], [], []>]: <() -> ()>
    {
      ^block3v1():
        lit.struct_field () [] [name: builtin.string "x", type: builtin.type lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": Dtype(int)]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": Index(1)]>)>)]>]: <() -> ()>
    };
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Mem___copyinit__, mojito_symbol: builtin.string "Mem.__copyinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Mem" []>) -> (kgen.none )>, <[Unspelled, ByrefResult], <false, false>, <1, Default>>, <[<"copy", Kw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>, lit.struct <"Mem" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"copy", false>, <"self", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.extern_generator () [] [builtin_sym_name: builtin.identifier Mem___moveinit__, mojito_symbol: builtin.string "Mem.__moveinit__", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Mem" []>) -> (kgen.none )>, <[DeinitMem, ByrefResult], <false, false>, <1, Default>>, <[<"move", Kw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>, lit.struct <"Mem" []>) -> (kgen.none )>, mojito_slots: mojito.slots <[<"move", false>, <"self", false>]>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>;
    kgen.generator () [] [builtin_sym_name: builtin.identifier copies, mojito_symbol: builtin.string "copies", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(false)>, Known(0)>) -> (lit.struct <"Mem" []>)>, <[Unspelled], <false, false>, <1, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)>, mojito_slots: mojito.slots <[<"m", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block4v1(s0_v0: lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !0:
        s1_v1 = lit.var_decl () [] [mojito_var: mojito.var <"n", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !1;
        r0_v2 = lit.ref_load (s0_v0) [] [mojito_var_use: mojito.var_use <Copy, Some("Mem.__copyinit__")>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)> !2;
        lit.ref_store (r0_v2, s1_v1) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), false>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !3;
        r1_v3 = lit.ref_load (s1_v1) [] [mojito_var_use: mojito.var_use <Copy, Some("Mem.__copyinit__")>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)> !4;
        hlcf.return r1_v3
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier moves, mojito_symbol: builtin.string "moves", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.ref <lit.struct <"Mem" []>, Implicit<0, 0> : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)>, <[OwnedInMem], <false, false>, <1, Default>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)>, mojito_slots: mojito.slots <[<"m", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block5v1(s0_v4: lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !5:
        s1_v5 = lit.var_decl () [] [mojito_var: mojito.var <"n", false>]: <() -> (lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>)> !6;
        r0_v6 = lit.load_consume (s0_v4) [] [mojito_var_use: mojito.var_use <Move, Some("Mem.__moveinit__")>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)> !7;
        lit.ref_store (r0_v6, s1_v5) [] [mojito_var_store: mojito.var_store <Some(lit.struct <"Mem" []>), false>]: <(lit.struct <"Mem" []>, lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> ()> !8;
        r1_v7 = lit.load_consume (s1_v5) [] [mojito_var_use: mojito.var_use <Move, Some("Mem.__moveinit__")>]: <(lit.ref <lit.struct <"Mem" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Mem" []>)> !9;
        hlcf.return r1_v7
    };
    kgen.generator () [] [builtin_sym_name: builtin.identifier copies_register, mojito_symbol: builtin.string "copies_register", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Reg" []>) -> (lit.struct <"Reg" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[<"r", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)>, mojito_slots: mojito.slots <[<"r", false>]>, mojito_body: mojito.body <Absent, [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block6v1(s0_v8: lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) !10:
        r0_v9 = lit.ref_load (s0_v8) [] [mojito_var_use: mojito.var_use <Copy, Absent>]: <(lit.ref <lit.struct <"Reg" []>, Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>, Known(0)>) -> (lit.struct <"Reg" []>)> !11;
        hlcf.return r0_v9
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [s0]]
!1 = [builtin_given_names = builtin.given_names [s1]]
!2 = @[fused[fused<mojito.span <646, 647, Absent>>["var_use.mojo": line: 26, column: 13], fused<mojito.span <646, 647, Some(0)>>["var_use.mojo": line: 26, column: 13]]], [builtin_given_names = builtin.given_names [r0]]
!3 = @[fused[fused<mojito.span <646, 647, Absent>>["var_use.mojo": line: 26, column: 13]]], []
!4 = @[fused[fused<mojito.span <659, 660, Absent>>["var_use.mojo": line: 27, column: 12], fused<mojito.span <659, 660, Some(1)>>["var_use.mojo": line: 27, column: 12]]], [builtin_given_names = builtin.given_names [r1]]
!5 = [builtin_given_names = builtin.given_names [s0]]
!6 = [builtin_given_names = builtin.given_names [s1]]
!7 = @[fused[fused<mojito.span <705, 707, Absent>>["var_use.mojo": line: 31, column: 13], fused<mojito.span <705, 707, Some(0)>>["var_use.mojo": line: 31, column: 13]]], [builtin_given_names = builtin.given_names [r0]]
!8 = @[fused[fused<mojito.span <705, 707, Absent>>["var_use.mojo": line: 31, column: 13]]], []
!9 = @[fused[fused<mojito.span <719, 721, Absent>>["var_use.mojo": line: 32, column: 12], fused<mojito.span <719, 721, Some(1)>>["var_use.mojo": line: 32, column: 12]]], [builtin_given_names = builtin.given_names [r1]]
!10 = [builtin_given_names = builtin.given_names [s0]]
!11 = @[fused[fused<mojito.span <771, 772, Absent>>["var_use.mojo": line: 36, column: 12], fused<mojito.span <771, 772, Some(0)>>["var_use.mojo": line: 36, column: 12]]], [builtin_given_names = builtin.given_names [r0]]
