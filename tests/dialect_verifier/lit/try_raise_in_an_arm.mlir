builtin.module @main 
{
  ^block1v1():
    kgen.generator () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(lit.struct <"Bool" []>, lit.struct <"Error" []>) -> (kgen.none )>, <[Unspelled, ByrefError], <true, false>, <0, Default>>, <[<"x0", PosOrKw, NotVararg, Absent>, <"__error__", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, functionType: builtin.type builtin.function <(lit.struct <"Bool" []>) -> (kgen.none )>, mojito_body: mojito.body <Some(9), [], [], [], []>, mojito_fn_decl: mojito.fn_decl <false, false, Absent, kgen.generator <[], kgen.none , <[] {}>, []>>]: <() -> ()>
    {
      ^block2v1(r0_v0: lit.struct <"Bool" []>) !0:
        r9_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <lit.struct <"SIMD" [Val(mojito.param <lit.struct <"DType" []> | Constant(Struct<"DType" ["_mlir_value": mojito.param <kgen.dtype  | Constant(Dtype(int))>]>)>), Val(mojito.param <lit.struct <"SIMDLength" []> | Constant(Struct<"SIMDLength" ["_mlir_value": mojito.param <mojito.index  | Constant(Index(1))>]>)>)]>, Known(0)>)> !1;
        lit.try () [] [label: builtin.string "try<0>", mojito_try_error_slots: mojito.try_error_slots <[Some(9)]>]: <() -> ()>
        {
          ^block3v1():
            hlcf.if (r0_v0) [] []: <(lit.struct <"Bool" []>) -> ()>
            {
              ^block4v1():
                lit.try_raise () [] [label: builtin.string "try<0>", handlerIndex: builtin.integer <0: i64>]: <() -> ()>
            }
            
            {
              ^block5v1():
                hlcf.yield () [] []: <() -> ()>
            };
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block6v1():
            lit.try_yield () [] []: <() -> ()>
        }
        
        {
          ^block7v1():
            hlcf.unreachable () [] []: <() -> ()>
        }
        
        {
          ^block8v1():
            lit.try_yield () [] []: <() -> ()>
        };
        hlcf.return 
    }
}

outlined_attributes:
!0 = [builtin_given_names = builtin.given_names [r0]]
!1 = [builtin_given_names = builtin.given_names [r9]]
