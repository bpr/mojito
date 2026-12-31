//! The op registry: each op the dialects register, with the tests that
//! refuse its malformed shapes.

/// Every op the dialects register, with the entry that added it.
pub const DIALECT_OPS: &[DialectOp] = &[
    DialectOp {
        name: "builtin.module",
        entry: "R3048",
        malformed_tests: &[],
    },
    DialectOp {
        name: "kgen.generator",
        entry: "R3048",
        malformed_tests: &[
            "kgen::ops::tests::a_generator_block_disagreeing_with_its_function_type_is_refused",
            "kgen::ops::tests::a_generator_with_two_blocks_is_refused",
            "kgen::ops::tests::a_generator_without_a_signature_or_a_level_is_refused",
            "kgen::ops::tests::a_generator_outside_a_module_is_refused",
            "tests/dialect_verifier/kgen/generator_error_slot_out_of_range",
            "tests/dialect_verifier/kgen/generator_receiver_missing",
        ],
    },
    DialectOp {
        name: "kgen.func",
        entry: "R3184",
        malformed_tests: &[
            "kgen::ops::tests::a_func_block_disagreeing_with_its_signature_is_refused",
            "kgen::ops::tests::a_func_with_a_parameter_list_is_refused",
            "kgen::ops::tests::a_func_with_two_blocks_is_refused",
            "kgen::ops::tests::a_func_without_a_signature_or_a_level_is_refused",
            "kgen::ops::tests::a_func_outside_a_module_is_refused",
            "tests/dialect_verifier/kgen/func_declaration_without_its_facts",
            "tests/dialect_verifier/kgen/func_receiver_missing",
        ],
    },
    DialectOp {
        name: "kgen.extern_generator",
        entry: "R3048",
        malformed_tests: &[
            "kgen::ops::tests::an_extern_generator_takes_its_signature_values",
            "tests/dialect_verifier/kgen/extern_generator_argument_constraint",
            "tests/dialect_verifier/kgen/extern_generator_argument_convention",
            "tests/dialect_verifier/kgen/extern_generator_argument_default_is_a_type",
            "tests/dialect_verifier/kgen/extern_generator_argument_default_is_another_functions",
            "tests/dialect_verifier/kgen/extern_generator_argument_pog_missing",
            "tests/dialect_verifier/kgen/extern_generator_collector_after_a_keyword_argument",
            "tests/dialect_verifier/kgen/extern_generator_collector_named",
            "tests/dialect_verifier/kgen/extern_generator_collector_repeated",
            "tests/dialect_verifier/kgen/extern_generator_declaration_missing",
            "tests/dialect_verifier/kgen/extern_generator_environment",
            "tests/dialect_verifier/kgen/extern_generator_error_without_a_raise",
            "tests/dialect_verifier/kgen/extern_generator_implicit_argument_order",
            "tests/dialect_verifier/kgen/extern_generator_implicit_origin_depth",
            "tests/dialect_verifier/kgen/extern_generator_implicit_origin_mutability",
            "tests/dialect_verifier/kgen/extern_generator_implicit_origin_of_a_consumed_argument",
            "tests/dialect_verifier/kgen/extern_generator_implicit_origin_order",
            "tests/dialect_verifier/kgen/extern_generator_implicit_origin_past_the_count",
            "tests/dialect_verifier/kgen/extern_generator_in_memory_result_beside_a_returned_one",
            "tests/dialect_verifier/kgen/extern_generator_keyword_collector_before_an_argument",
            "tests/dialect_verifier/kgen/extern_generator_mut_argument_by_value",
            "tests/dialect_verifier/kgen/extern_generator_origin_parameter_constraint",
            "tests/dialect_verifier/kgen/extern_generator_parameter_constraint_order",
            "tests/dialect_verifier/kgen/extern_generator_parameter_declaration_missing",
            "tests/dialect_verifier/kgen/extern_generator_parameter_kind",
            "tests/dialect_verifier/kgen/extern_generator_parameter_passing",
            "tests/dialect_verifier/kgen/extern_generator_positional_argument_after_a_keyword_one",
            "tests/dialect_verifier/kgen/extern_generator_read_argument_by_value",
            "tests/dialect_verifier/kgen/extern_generator_receiver_by_keyword",
            "tests/dialect_verifier/kgen/extern_generator_receiver_missing",
            "tests/dialect_verifier/kgen/extern_generator_ref_result_by_value",
            "tests/dialect_verifier/kgen/extern_generator_region_binders_of_a_function",
            "tests/dialect_verifier/kgen/extern_generator_result_extra",
            "tests/dialect_verifier/kgen/extern_generator_type_parameter_default",
            "tests/dialect_verifier/kgen/extern_generator_value_parameter_variadic",
            "tests/dialect_verifier/kgen/extern_generator_var_argument_by_value",
        ],
    },
    DialectOp {
        name: "hlcf.return",
        entry: "R3048",
        malformed_tests: &["kgen::ops::tests::returns_are_checked"],
    },
    DialectOp {
        name: "lit.trait_decl",
        entry: "R3078",
        malformed_tests: &[
            "tests/dialect_verifier/lit/trait_decl_holds_another_op",
            "tests/dialect_verifier/lit/trait_decl_message_without_module",
            "tests/dialect_verifier/lit/trait_decl_module_without_message",
            "tests/dialect_verifier/lit/trait_decl_outside_a_module",
            "tests/dialect_verifier/lit/trait_decl_parameter_declaration_missing",
            "tests/dialect_verifier/lit/trait_decl_params_missing",
            "tests/dialect_verifier/lit/trait_decl_parents_missing",
            "tests/dialect_verifier/lit/trait_decl_symbol_missing",
        ],
    },
    DialectOp {
        name: "lit.fn",
        entry: "R3078",
        malformed_tests: &[
            "tests/dialect_verifier/lit/fn_argument_missing",
            "tests/dialect_verifier/lit/fn_facts_missing",
            "tests/dialect_verifier/lit/fn_function_type",
            "tests/dialect_verifier/lit/fn_outside_a_trait",
            "tests/dialect_verifier/lit/fn_raises",
            "tests/dialect_verifier/lit/fn_receiver_missing",
            "tests/dialect_verifier/lit/fn_source_name_missing",
            "tests/dialect_verifier/lit/fn_with_a_body",
        ],
    },
    DialectOp {
        name: "lit.struct_decl",
        entry: "R3077",
        malformed_tests: &[
            "tests/dialect_verifier/lit/struct_decl_associated_value_parameter_kind",
            "tests/dialect_verifier/lit/struct_decl_associated_value_parameters",
            "tests/dialect_verifier/lit/struct_decl_canonical_trait_missing",
            "tests/dialect_verifier/lit/struct_decl_conditions_missing",
            "tests/dialect_verifier/lit/struct_decl_constraint_of_no_parameter",
            "tests/dialect_verifier/lit/struct_decl_convention",
            "tests/dialect_verifier/lit/struct_decl_convention_missing",
            "tests/dialect_verifier/lit/struct_decl_facts_missing",
            "tests/dialect_verifier/lit/struct_decl_holds_another_op",
            "tests/dialect_verifier/lit/struct_decl_linear_type_error_msg_missing",
            "tests/dialect_verifier/lit/struct_decl_outside_a_module",
            "tests/dialect_verifier/lit/struct_decl_parameter_declaration_missing",
            "tests/dialect_verifier/lit/struct_decl_params_missing",
            "tests/dialect_verifier/lit/struct_decl_symbol_missing",
        ],
    },
    DialectOp {
        name: "lit.struct_field",
        entry: "R3077",
        malformed_tests: &[
            "tests/dialect_verifier/lit/struct_field_name_missing",
            "tests/dialect_verifier/lit/struct_field_outside_a_struct",
            "tests/dialect_verifier/lit/struct_field_type_missing",
        ],
    },
    DialectOp {
        name: "lit.alias_decl",
        entry: "R3077",
        malformed_tests: &[
            "tests/dialect_verifier/lit/alias_decl_outside_a_struct",
            "tests/dialect_verifier/lit/alias_decl_param_decl_missing",
            "tests/dialect_verifier/lit/alias_decl_value_missing",
            "tests/dialect_verifier/lit/alias_decl_value_type",
        ],
    },
    DialectOp {
        name: "kgen.conformance",
        entry: "R3077",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/conformance_holds_another_op",
            "tests/dialect_verifier/kgen/conformance_outside_a_struct",
            "tests/dialect_verifier/kgen/conformance_trait_missing",
        ],
    },
    DialectOp {
        name: "kgen.witness",
        entry: "R3077",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/witness_member_missing",
            "tests/dialect_verifier/kgen/witness_outside_a_conformance",
            "tests/dialect_verifier/kgen/witness_requirement_missing",
        ],
    },
    DialectOp {
        name: "hlcf.if",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/hlcf/if_condition_missing",
            "tests/dialect_verifier/hlcf/if_condition_type",
            "tests/dialect_verifier/hlcf/if_elif_condition_missing",
            "tests/dialect_verifier/hlcf/if_empty_block",
            "tests/dialect_verifier/hlcf/if_region_missing",
        ],
    },
    DialectOp {
        name: "hlcf.if_elifcond_yield",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/hlcf/if_elifcond_yield_condition_missing",
            "tests/dialect_verifier/hlcf/if_elifcond_yield_outside_a_condition",
        ],
    },
    DialectOp {
        name: "hlcf.yield",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/hlcf/yield_operand_missing",
            "tests/dialect_verifier/hlcf/yield_operand_type",
            "tests/dialect_verifier/hlcf/yield_reference_mutability",
        ],
    },
    DialectOp {
        name: "hlcf.loop",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/loop_operand_type"],
    },
    DialectOp {
        name: "hlcf.break",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/hlcf/break_label_unknown",
            "tests/dialect_verifier/hlcf/break_outside_a_loop",
        ],
    },
    DialectOp {
        name: "hlcf.continue",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/continue_outside_a_loop"],
    },
    DialectOp {
        name: "hlcf.match",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/match_case_missing"],
    },
    DialectOp {
        name: "hlcf.match_next",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/match_next_outside_a_case"],
    },
    DialectOp {
        name: "hlcf.match_complete",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/match_complete_operand_extra"],
    },
    DialectOp {
        name: "hlcf.comptime_if",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/hlcf/comptime_if_condition_is_no_expression",
            "tests/dialect_verifier/hlcf/comptime_if_condition_missing",
            "tests/dialect_verifier/hlcf/comptime_if_condition_type",
            "tests/dialect_verifier/hlcf/comptime_if_region_extra",
        ],
    },
    DialectOp {
        name: "hlcf.comptime_yield",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/comptime_yield_operand_extra"],
    },
    DialectOp {
        name: "hlcf.comptime_for",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/hlcf/comptime_for_else_breaks",
            "tests/dialect_verifier/hlcf/comptime_for_initial_missing",
            "tests/dialect_verifier/hlcf/comptime_for_param_decl_missing",
            "tests/dialect_verifier/hlcf/comptime_for_param_decl_type",
            "tests/dialect_verifier/hlcf/comptime_for_result_missing",
            "tests/dialect_verifier/hlcf/comptime_for_result_type",
            "tests/dialect_verifier/hlcf/comptime_for_test_missing",
        ],
    },
    DialectOp {
        name: "hlcf.comptime_for_break",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/comptime_for_break_outside_a_comptime_for"],
    },
    DialectOp {
        name: "hlcf.comptime_for_continue",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/hlcf/comptime_for_continue_outside_a_comptime_for",
        ],
    },
    DialectOp {
        name: "hlcf.unreachable",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/unreachable_outside_a_function"],
    },
    DialectOp {
        name: "lit.try",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/lit/try_error_slot_missing",
            "tests/dialect_verifier/lit/try_error_slot_out_of_range",
            "tests/dialect_verifier/lit/try_finally_of_two_blocks",
            "tests/dialect_verifier/lit/try_handler_missing",
            "tests/dialect_verifier/lit/try_label_missing",
        ],
    },
    DialectOp {
        name: "lit.try_yield",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/lit/try_yield_in_an_if",
            "tests/dialect_verifier/lit/try_yield_outside_a_try",
        ],
    },
    DialectOp {
        name: "lit.try_raise",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/lit/try_raise_handler_out_of_range",
            "tests/dialect_verifier/lit/try_raise_label_unknown",
            "tests/dialect_verifier/lit/try_raise_operand_extra",
        ],
    },
    DialectOp {
        name: "lit.error_return",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/lit/error_return_in_a_function_that_does_not_raise",
            "tests/dialect_verifier/lit/error_return_operand_extra",
        ],
    },
    DialectOp {
        name: "kgen.call",
        entry: "R3052",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/call_callee_is_no_symbol",
            "tests/dialect_verifier/kgen/call_application_missing",
            "tests/dialect_verifier/kgen/call_origin_argument_unbound",
            "tests/dialect_verifier/kgen/call_error_slot_missing",
            "tests/dialect_verifier/kgen/call_spread_past_its_arguments",
            "tests/dialect_verifier/kgen/call_application_in_a_register",
            "tests/dialect_verifier/kgen/call_raise_flag_type",
            "tests/dialect_verifier/kgen/call_error_slot_by_value",
            "tests/dialect_verifier/kgen/call_error_slot_type",
            "tests/dialect_verifier/kgen/call_error_region_missing",
            "tests/dialect_verifier/kgen/call_result_read_before_its_error_region",
            "tests/dialect_verifier/kgen/call_signature_unlike_its_generator",
            "tests/dialect_verifier/kgen/call_undeclared",
            "tests/dialect_verifier/kgen/call_captures_nothing",
            "tests/dialect_verifier/kgen/call_captured_root_of_no_slot",
            "tests/dialect_verifier/kgen/call_captured_root_missing",
        ],
    },
    DialectOp {
        name: "kgen.call_indirect",
        entry: "R3052",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/call_indirect_of_a_struct",
            "tests/dialect_verifier/kgen/call_indirect_instantiated_contract_missing",
            "tests/dialect_verifier/kgen/call_indirect_parameters",
        ],
    },
    DialectOp {
        name: "kgen.call_param",
        entry: "R3087",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/call_param_callee_is_no_witness",
            "tests/dialect_verifier/kgen/call_param_witness_typed_by_no_generator",
            "tests/dialect_verifier/kgen/call_param_reference_result_by_value",
            "tests/dialect_verifier/kgen/call_param_adapter_off_next",
            "tests/dialect_verifier/kgen/call_param_receiver_missing",
            "tests/dialect_verifier/kgen/call_param_spread_past_its_arguments",
        ],
    },
    DialectOp {
        name: "mojito.call_method",
        entry: "R3052",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/call_method_reference_result_by_value",
            "tests/dialect_verifier/mojito/call_method_adapter_off_next",
            "tests/dialect_verifier/mojito/call_method_unresolved_spread",
            "tests/dialect_verifier/mojito/call_method_contract_missing",
            "tests/dialect_verifier/mojito/call_method_parameters_are_no_generator",
            "tests/dialect_verifier/mojito/call_method_spread_past_its_arguments",
        ],
    },
    DialectOp {
        name: "kgen.param_constant",
        entry: "R3053",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/param_constant_value_is_no_expression",
            "tests/dialect_verifier/kgen/param_constant_result_type",
            "tests/dialect_verifier/kgen/param_constant_string_result_type",
            "tests/dialect_verifier/kgen/param_constant_generator_result_type",
            "tests/dialect_verifier/kgen/param_constant_name_list_of_no_strings",
            "tests/dialect_verifier/kgen/param_constant_simd_count",
            "tests/dialect_verifier/kgen/param_constant_simd_unresolved_type",
        ],
    },
    DialectOp {
        name: "mojito.literal_materialize",
        entry: "R3053",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/literal_materialize_to_a_struct",
            "tests/dialect_verifier/mojito/literal_materialize_of_no_literal",
        ],
    },
    DialectOp {
        name: "mojito.store_to_mem",
        entry: "R3053",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/store_to_mem_into_no_reference",
            "tests/dialect_verifier/mojito/store_to_mem_referent_type",
        ],
    },
    DialectOp {
        name: "kgen.is_run_in_comptime_interpreter",
        entry: "R3053",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/is_run_in_comptime_interpreter_result_type",
        ],
    },
    DialectOp {
        name: "kgen.source_loc",
        entry: "R3053",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/source_loc_inline_count_missing",
            "tests/dialect_verifier/kgen/source_loc_inline_count_type",
            "tests/dialect_verifier/kgen/source_loc_sites_missing",
            "tests/dialect_verifier/kgen/source_loc_inlined_frames_missing",
            "tests/dialect_verifier/kgen/source_loc_result_type",
            "tests/dialect_verifier/kgen/source_loc_result_of_another_struct",
        ],
    },
    DialectOp {
        name: "pop.stack_allocation",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/pop/stack_allocation_count",
            "tests/dialect_verifier/pop/stack_allocation_into_no_pointer",
            "tests/dialect_verifier/pop/stack_allocation_count_missing",
        ],
    },
    DialectOp {
        name: "pop.stack_alloc_lifetime_start",
        entry: "R3119",
        malformed_tests: &[
            "tests/dialect_verifier/pop/stack_alloc_lifetime_start_of_no_allocation",
            "tests/dialect_verifier/pop/stack_alloc_lifetime_start_of_an_unmarked_allocation",
        ],
    },
    DialectOp {
        name: "pop.stack_alloc_lifetime_end",
        entry: "R3119",
        malformed_tests: &[
            "tests/dialect_verifier/pop/stack_alloc_lifetime_end_names_an_allocation_twice",
        ],
    },
    DialectOp {
        name: "pop.load",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/pop/load_through_no_address",
            "tests/dialect_verifier/pop/load_result_type",
            "tests/dialect_verifier/pop/load_ordering",
            "tests/dialect_verifier/pop/load_scope_beside_no_atomic_ordering",
        ],
    },
    DialectOp {
        name: "pop.store",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/pop/store_operand_type",
            "tests/dialect_verifier/pop/store_scope_beside_no_atomic_ordering",
            "tests/dialect_verifier/pop/store_of_a_scalars_storage",
            "tests/dialect_verifier/pop/store_ordering",
        ],
    },
    DialectOp {
        name: "kgen.struct_gep",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/struct_gep_through_no_pointer",
            "tests/dialect_verifier/kgen/struct_gep_into_no_pointer",
            "tests/dialect_verifier/kgen/struct_gep_index_missing",
            "tests/dialect_verifier/kgen/struct_gep_of_no_struct",
            "tests/dialect_verifier/kgen/struct_gep_index_out_of_bounds",
            "tests/dialect_verifier/kgen/struct_gep_result_type",
        ],
    },
    DialectOp {
        name: "pop.array_gep",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/pop/array_gep_into_no_array",
            "tests/dialect_verifier/pop/array_gep_index_type",
            "tests/dialect_verifier/pop/array_gep_result_type",
        ],
    },
    DialectOp {
        name: "pop.pointer_bitcast",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/pop/pointer_bitcast_between_kinds",
            "tests/dialect_verifier/pop/pointer_bitcast_mutability",
        ],
    },
    DialectOp {
        name: "pop.global_constant",
        entry: "R3200",
        malformed_tests: &[
            "tests/dialect_verifier/pop/global_constant_value_missing",
            "tests/dialect_verifier/pop/global_constant_into_no_pointer",
            "tests/dialect_verifier/pop/global_constant_value_type",
        ],
    },
    DialectOp {
        name: "pop.variant_bitcast",
        entry: "R3201",
        malformed_tests: &[
            "tests/dialect_verifier/pop/variant_bitcast_of_no_variant",
            "tests/dialect_verifier/pop/variant_bitcast_into_no_pointer",
            "tests/dialect_verifier/pop/variant_bitcast_index_missing",
            "tests/dialect_verifier/pop/variant_bitcast_index_out_of_bounds",
            "tests/dialect_verifier/pop/variant_bitcast_result_type",
        ],
    },
    DialectOp {
        name: "pop.variant_discr_gep",
        entry: "R3201",
        malformed_tests: &[
            "tests/dialect_verifier/pop/variant_discr_gep_of_no_variant",
            "tests/dialect_verifier/pop/variant_discr_gep_result_signed",
            "tests/dialect_verifier/pop/variant_discr_gep_result_vector",
        ],
    },
    DialectOp {
        name: "mojito.variant_tag",
        entry: "R3201",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/variant_tag_of_no_variant",
            "tests/dialect_verifier/mojito/variant_tag_result_type",
        ],
    },
    DialectOp {
        name: "kgen.variant_create",
        entry: "R3202",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/variant_create_of_no_variant",
            "tests/dialect_verifier/kgen/variant_create_index_missing",
            "tests/dialect_verifier/kgen/variant_create_index_out_of_bounds",
            "tests/dialect_verifier/kgen/variant_create_operand_type",
        ],
    },
    DialectOp {
        name: "kgen.variant_is",
        entry: "R3202",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/variant_is_of_no_variant",
            "tests/dialect_verifier/kgen/variant_is_index_missing",
            "tests/dialect_verifier/kgen/variant_is_index_out_of_bounds",
            "tests/dialect_verifier/kgen/variant_is_result_type",
        ],
    },
    DialectOp {
        name: "kgen.variant_get",
        entry: "R3202",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/variant_get_of_no_variant",
            "tests/dialect_verifier/kgen/variant_get_index_missing",
            "tests/dialect_verifier/kgen/variant_get_index_out_of_bounds",
            "tests/dialect_verifier/kgen/variant_get_result_type",
        ],
    },
    DialectOp {
        name: "mojito.variant_take",
        entry: "R3202",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/variant_take_of_no_variant",
            "tests/dialect_verifier/mojito/variant_take_index_missing",
            "tests/dialect_verifier/mojito/variant_take_index_out_of_bounds",
            "tests/dialect_verifier/mojito/variant_take_result_type",
        ],
    },
    DialectOp {
        name: "mojito.variant_copy",
        entry: "R3202",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/variant_copy_of_no_variant",
            "tests/dialect_verifier/mojito/variant_copy_index_missing",
            "tests/dialect_verifier/mojito/variant_copy_index_out_of_bounds",
            "tests/dialect_verifier/mojito/variant_copy_result_type",
        ],
    },
    DialectOp {
        name: "lit.ref_to_pointer",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ref_to_pointer_of_no_reference",
            "tests/dialect_verifier/lit/ref_to_pointer_result_type",
        ],
    },
    DialectOp {
        name: "mojito.pointer_convert",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/pointer_convert_of_no_address",
            "tests/dialect_verifier/mojito/pointer_convert_of_a_reference_to_its_pointer",
        ],
    },
    DialectOp {
        name: "kgen.struct_create",
        entry: "R3055",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/struct_create_of_no_struct",
            "tests/dialect_verifier/kgen/struct_create_operand_missing",
            "tests/dialect_verifier/kgen/struct_create_operand_type",
            "tests/dialect_verifier/kgen/struct_create_field_missing",
            "tests/dialect_verifier/kgen/struct_create_field_type",
            "tests/dialect_verifier/kgen/struct_create_of_an_application_field_missing",
            "tests/dialect_verifier/kgen/struct_create_undeclared",
        ],
    },
    DialectOp {
        name: "kgen.struct_extract",
        entry: "R3055",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/struct_extract_of_no_struct",
            "tests/dialect_verifier/kgen/struct_extract_index_missing",
            "tests/dialect_verifier/kgen/struct_extract_index_type",
            "tests/dialect_verifier/kgen/struct_extract_index_out_of_bounds",
            "tests/dialect_verifier/kgen/struct_extract_result_type",
        ],
    },
    DialectOp {
        name: "kgen.struct_concat",
        entry: "R3055",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/struct_concat_of_nothing",
            "tests/dialect_verifier/kgen/struct_concat_of_no_struct",
            "tests/dialect_verifier/kgen/struct_concat_result_type",
            "tests/dialect_verifier/kgen/struct_concat_into_no_struct",
        ],
    },
    DialectOp {
        name: "kgen.struct_load_indirect",
        entry: "R3055",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/struct_load_indirect_of_no_struct",
            "tests/dialect_verifier/kgen/struct_load_indirect_of_no_pointers",
            "tests/dialect_verifier/kgen/struct_load_indirect_result_type",
        ],
    },
    DialectOp {
        name: "mojito.field_get",
        entry: "R3055",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/field_get_name_missing",
            "tests/dialect_verifier/mojito/field_get_of_no_struct",
        ],
    },
    DialectOp {
        name: "mojito.closure_make",
        entry: "R3055",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/closure_make_callee_missing",
            "tests/dialect_verifier/mojito/closure_make_into_no_callable",
            "tests/dialect_verifier/mojito/closure_make_capture_by_value",
            "tests/dialect_verifier/mojito/closure_make_undeclared",
        ],
    },
    DialectOp {
        name: "pop.add",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/add_of_no_lanes",
            "tests/dialect_verifier/pop/add_of_two_types",
        ],
    },
    DialectOp {
        name: "pop.sub",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/sub_of_no_lanes"],
    },
    DialectOp {
        name: "pop.mul",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/mul_of_no_lanes"],
    },
    DialectOp {
        name: "pop.div",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/div_of_no_lanes"],
    },
    DialectOp {
        name: "pop.floordiv",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/floordiv_of_no_lanes",
            "tests/dialect_verifier/pop/floordiv_fastmath",
        ],
    },
    DialectOp {
        name: "pop.shl",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/shl_of_no_lanes",
            "tests/dialect_verifier/pop/shl_of_floats",
        ],
    },
    DialectOp {
        name: "pop.shr",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/shr_of_no_lanes"],
    },
    DialectOp {
        name: "pop.simd_and",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/simd_and_of_no_lanes"],
    },
    DialectOp {
        name: "pop.simd_or",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/simd_or_of_no_lanes"],
    },
    DialectOp {
        name: "pop.simd_xor",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/simd_xor_of_no_lanes"],
    },
    DialectOp {
        name: "pop.cmp",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/cmp_predicate_missing",
            "tests/dialect_verifier/pop/cmp_of_no_lanes",
            "tests/dialect_verifier/pop/cmp_result_type",
        ],
    },
    DialectOp {
        name: "pop.neg",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/neg_of_no_lanes"],
    },
    DialectOp {
        name: "pop.rem",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/rem_of_no_lanes"],
    },
    DialectOp {
        name: "pop.abs",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/abs_of_no_lanes"],
    },
    DialectOp {
        name: "pop.round",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/round_of_no_lanes"],
    },
    DialectOp {
        name: "pop.floor",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/floor_of_no_lanes"],
    },
    DialectOp {
        name: "pop.ceil",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/ceil_of_no_lanes"],
    },
    DialectOp {
        name: "pop.trunc",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/trunc_of_no_lanes"],
    },
    DialectOp {
        name: "pop.fma",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/fma_of_no_lanes"],
    },
    DialectOp {
        name: "pop.max",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/max_of_no_lanes"],
    },
    DialectOp {
        name: "pop.min",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/min_of_no_lanes"],
    },
    DialectOp {
        name: "pop.string_size",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/string_size_result_type",
            "tests/dialect_verifier/pop/string_size_operand_type",
        ],
    },
    DialectOp {
        name: "pop.string_address",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/string_address_result_type",
            "tests/dialect_verifier/pop/string_address_operand_type",
        ],
    },
    DialectOp {
        name: "pop.dtype_to_ui8",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/dtype_to_ui8_operand_type",
            "tests/dialect_verifier/pop/dtype_to_ui8_result_type",
        ],
    },
    DialectOp {
        name: "pop.dtype_from_ui8",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/dtype_from_ui8_result_type",
            "tests/dialect_verifier/pop/dtype_from_ui8_operand_type",
        ],
    },
    DialectOp {
        name: "pop.pointer_to_index",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/pointer_to_index_operand_type",
            "tests/dialect_verifier/pop/pointer_to_index_result_type",
        ],
    },
    DialectOp {
        name: "pop.offset",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/offset_of_no_pointer",
            "tests/dialect_verifier/pop/offset_index_type",
            "tests/dialect_verifier/pop/offset_result_type",
        ],
    },
    DialectOp {
        name: "pop.cast_to_builtin",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/cast_to_builtin_result_type"],
    },
    DialectOp {
        name: "pop.cast_from_builtin",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/cast_from_builtin_operand_type"],
    },
    DialectOp {
        name: "pop.select",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/select_condition_type",
            "tests/dialect_verifier/pop/select_of_two_types",
        ],
    },
    DialectOp {
        name: "index.add",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/add_of_no_index"],
    },
    DialectOp {
        name: "index.sub",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/sub_of_no_index"],
    },
    DialectOp {
        name: "index.mul",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/mul_of_no_index"],
    },
    DialectOp {
        name: "index.divs",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/divs_of_no_index"],
    },
    DialectOp {
        name: "index.floordivs",
        entry: "R3804",
        malformed_tests: &["tests/dialect_verifier/index/floordivs_of_no_index"],
    },
    DialectOp {
        name: "index.and",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/and_of_no_index"],
    },
    DialectOp {
        name: "index.shrs",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/shrs_of_no_index"],
    },
    DialectOp {
        name: "index.cmp",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/index/cmp_predicate_missing",
            "tests/dialect_verifier/index/cmp_operand_type",
            "tests/dialect_verifier/index/cmp_result_type",
        ],
    },
    DialectOp {
        name: "mojito.not",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/mojito/not_of_no_condition"],
    },
    DialectOp {
        name: "mojito.operator_call",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/operator_call_operator_missing",
            "tests/dialect_verifier/mojito/operator_call_operator_unknown",
        ],
    },
    DialectOp {
        name: "mojito.scalar_truth",
        entry: "R3365",
        malformed_tests: &["tests/dialect_verifier/mojito/scalar_truth_result_type"],
    },
    DialectOp {
        name: "mojito.value_copy",
        entry: "R3057",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/value_copy_member_in_a_lowered_body",
            "tests/dialect_verifier/mojito/value_copy_result_type",
        ],
    },
    DialectOp {
        name: "mojito.value_move",
        entry: "R3057",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/value_move_member_in_a_lowered_body",
            "tests/dialect_verifier/mojito/value_move_result_type",
        ],
    },
    DialectOp {
        name: "mojito.drop_reg",
        entry: "R3057",
        malformed_tests: &["tests/dialect_verifier/mojito/drop_reg_member_in_a_lowered_body"],
    },
    DialectOp {
        name: "pop.array_create",
        entry: "R3059",
        malformed_tests: &[
            "tests/dialect_verifier/pop/array_create_into_no_array",
            "tests/dialect_verifier/pop/array_create_size_unknown",
            "tests/dialect_verifier/pop/array_create_operand_missing",
            "tests/dialect_verifier/pop/array_create_operand_type",
        ],
    },
    DialectOp {
        name: "pop.array_repeat",
        entry: "R3059",
        malformed_tests: &[
            "tests/dialect_verifier/pop/array_repeat_into_no_array",
            "tests/dialect_verifier/pop/array_repeat_of_nothing",
            "tests/dialect_verifier/pop/array_repeat_operand_type",
        ],
    },
    DialectOp {
        name: "pop.array_get",
        entry: "R3059",
        malformed_tests: &[
            "tests/dialect_verifier/pop/array_get_of_no_array",
            "tests/dialect_verifier/pop/array_get_index_missing",
            "tests/dialect_verifier/pop/array_get_index_type",
            "tests/dialect_verifier/pop/array_get_index_out_of_bounds",
            "tests/dialect_verifier/pop/array_get_index_below_zero",
            "tests/dialect_verifier/pop/array_get_result_type",
        ],
    },
    DialectOp {
        name: "pop.array_replace",
        entry: "R3059",
        malformed_tests: &[
            "tests/dialect_verifier/pop/array_replace_of_no_array",
            "tests/dialect_verifier/pop/array_replace_result_type",
            "tests/dialect_verifier/pop/array_replace_index_missing",
            "tests/dialect_verifier/pop/array_replace_index_out_of_bounds",
            "tests/dialect_verifier/pop/array_replace_operand_type",
        ],
    },
    DialectOp {
        name: "kgen.rebind",
        entry: "R3060",
        malformed_tests: &["tests/dialect_verifier/kgen/rebind_operand_extra"],
    },
    DialectOp {
        name: "kgen.param_assert",
        entry: "R3060",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/param_assert_cond_is_no_expression",
            "tests/dialect_verifier/kgen/param_assert_cond_type",
            "tests/dialect_verifier/kgen/param_assert_message_is_no_expression",
            "tests/dialect_verifier/kgen/param_assert_message_type",
        ],
    },
    DialectOp {
        name: "pop.simd_splat",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/simd_splat_size",
            "tests/dialect_verifier/pop/simd_splat_operand_type",
        ],
    },
    DialectOp {
        name: "pop.cast",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/cast_into_no_vector",
            "tests/dialect_verifier/pop/cast_width",
            "tests/dialect_verifier/pop/cast_into_addresses",
        ],
    },
    DialectOp {
        name: "pop.bitcast",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/bitcast_into_addresses",
            "tests/dialect_verifier/pop/bitcast_size",
        ],
    },
    DialectOp {
        name: "pop.simd_shuffle",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/simd_shuffle_of_two_types",
            "tests/dialect_verifier/pop/simd_shuffle_mask_missing",
            "tests/dialect_verifier/pop/simd_shuffle_result_dtype",
            "tests/dialect_verifier/pop/simd_shuffle_result_width",
            "tests/dialect_verifier/pop/simd_shuffle_mask_out_of_bounds",
            "tests/dialect_verifier/pop/simd_shuffle_mask_type",
        ],
    },
    DialectOp {
        name: "pop.simd_select",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/simd_select_of_two_types",
            "tests/dialect_verifier/pop/simd_select_condition_type",
        ],
    },
    DialectOp {
        name: "pop.simd_extractelement",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/simd_extractelement_of_no_vector",
            "tests/dialect_verifier/pop/simd_extractelement_position_type",
            "tests/dialect_verifier/pop/simd_extractelement_result_type",
        ],
    },
    DialectOp {
        name: "pop.simd_insertelement",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/simd_insertelement_result_type",
            "tests/dialect_verifier/pop/simd_insertelement_operand_type",
            "tests/dialect_verifier/pop/simd_insertelement_position_type",
        ],
    },
    DialectOp {
        name: "pop.simd_reduce_and",
        entry: "R3061",
        malformed_tests: &["tests/dialect_verifier/pop/simd_reduce_and_of_floats"],
    },
    DialectOp {
        name: "pop.simd_reduce_or",
        entry: "R3061",
        malformed_tests: &["tests/dialect_verifier/pop/simd_reduce_or_result_type"],
    },
    DialectOp {
        name: "pop.atomic_rmw",
        entry: "R3062",
        malformed_tests: &[
            "tests/dialect_verifier/pop/atomic_rmw_bin_op_missing",
            "tests/dialect_verifier/pop/atomic_rmw_operand_type",
            "tests/dialect_verifier/pop/atomic_rmw_result_type",
            "tests/dialect_verifier/pop/atomic_rmw_of_a_bool",
            "tests/dialect_verifier/pop/atomic_rmw_through_no_address",
        ],
    },
    DialectOp {
        name: "pop.atomic_cmpxchg",
        entry: "R3062",
        malformed_tests: &[
            "tests/dialect_verifier/pop/atomic_cmpxchg_failure_ordering_missing",
            "tests/dialect_verifier/pop/atomic_cmpxchg_compared_type",
            "tests/dialect_verifier/pop/atomic_cmpxchg_of_two_types",
            "tests/dialect_verifier/pop/atomic_cmpxchg_of_a_float",
            "tests/dialect_verifier/pop/atomic_cmpxchg_result_type",
            "tests/dialect_verifier/pop/atomic_cmpxchg_new_value_type",
        ],
    },
    DialectOp {
        name: "pop.fence",
        entry: "R3062",
        malformed_tests: &[
            "tests/dialect_verifier/pop/fence_ordering_missing",
            "tests/dialect_verifier/pop/fence_ordering",
            "tests/dialect_verifier/pop/fence_scope_type",
            "tests/dialect_verifier/pop/fence_ordering_is_no_ordering",
        ],
    },
    DialectOp {
        name: "pop.external_call",
        entry: "R3062",
        malformed_tests: &[
            "tests/dialect_verifier/pop/external_call_callee_missing",
            "tests/dialect_verifier/pop/external_call_result_extra",
            "tests/dialect_verifier/pop/external_call_unknown",
            "tests/dialect_verifier/pop/external_call_arity",
            "tests/dialect_verifier/pop/external_call_operand_type",
            "tests/dialect_verifier/pop/external_call_result_missing",
            "tests/dialect_verifier/pop/external_call_result_of_a_void_callee",
            "tests/dialect_verifier/pop/external_call_result_type",
        ],
    },
    DialectOp {
        name: "pop.call_llvm_intrinsic",
        entry: "R3062",
        malformed_tests: &[
            "tests/dialect_verifier/pop/call_llvm_intrinsic_name_missing",
            "tests/dialect_verifier/pop/call_llvm_intrinsic_side_effect_flag_missing",
            "tests/dialect_verifier/pop/call_llvm_intrinsic_spread_past_its_operands",
            "tests/dialect_verifier/pop/call_llvm_intrinsic_spreads_no_struct",
            "tests/dialect_verifier/pop/call_llvm_intrinsic_result_extra",
        ],
    },
    DialectOp {
        name: "mojito.unrealized_conversion_cast",
        entry: "R3186",
        malformed_tests: &["reconcile_unrealized_casts::tests::a_cast_of_no_result_is_refused"],
    },
    DialectOp {
        name: "mojito.trap_if",
        entry: "R3219",
        malformed_tests: &[
            "mojito::trap::tests::a_trap_on_another_condition_is_refused",
            "mojito::trap::tests::a_trap_without_its_category_is_refused",
        ],
    },
    DialectOp {
        name: "lit.var_decl",
        entry: "R3264",
        malformed_tests: &[
            "tests/dialect_verifier/lit/var_decl_var_missing",
            "tests/dialect_verifier/lit/var_decl_into_no_reference",
            "tests/dialect_verifier/lit/var_decl_outside_a_generator",
        ],
    },
    DialectOp {
        name: "mojito.var_declare",
        entry: "R3264",
        malformed_tests: &["tests/dialect_verifier/mojito/var_declare_of_no_slot"],
    },
    DialectOp {
        name: "lit.ref_load",
        entry: "R3264",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ref_load_through_no_reference",
            "tests/dialect_verifier/lit/ref_load_access_missing",
            "tests/dialect_verifier/lit/ref_load_of_a_place_access_missing",
            "tests/dialect_verifier/lit/ref_load_of_a_move",
        ],
    },
    DialectOp {
        name: "lit.load_consume",
        entry: "R3264",
        malformed_tests: &[
            "tests/dialect_verifier/lit/load_consume_through_no_reference",
            "tests/dialect_verifier/lit/load_consume_of_a_copy",
            "tests/dialect_verifier/lit/load_consume_use_of_no_slot",
        ],
    },
    DialectOp {
        name: "lit.ref_store",
        entry: "R3264",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ref_store_through_no_reference",
            "tests/dialect_verifier/lit/ref_store_access_missing",
            "tests/dialect_verifier/lit/ref_store_of_a_place_access_missing",
            "tests/dialect_verifier/lit/ref_store_definition_of_no_slot",
        ],
    },
    DialectOp {
        name: "lit.ref_struct_ger",
        entry: "R3264",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ref_struct_ger_of_two_elements",
            "tests/dialect_verifier/lit/ref_struct_ger_through_no_reference",
        ],
    },
    DialectOp {
        name: "mojito.ref_project",
        entry: "R3264",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/ref_project_step_missing",
            "tests/dialect_verifier/mojito/ref_project_through_no_reference",
            "tests/dialect_verifier/mojito/ref_project_index_missing",
        ],
    },
    DialectOp {
        name: "mojito.storage_get",
        entry: "R3264",
        malformed_tests: &["tests/dialect_verifier/mojito/storage_get_intrinsic_missing"],
    },
    DialectOp {
        name: "mojito.ref_make",
        entry: "R3265",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/ref_make_place_missing",
            "tests/dialect_verifier/mojito/ref_make_of_no_place",
            "tests/dialect_verifier/mojito/ref_make_into_no_reference",
        ],
    },
    DialectOp {
        name: "lit.ownership_use",
        entry: "R3265",
        malformed_tests: &["tests/dialect_verifier/lit/ownership_use_of_no_slot"],
    },
    DialectOp {
        name: "lit.ref_pack_create",
        entry: "R3265",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ref_pack_create_operand_type",
            "tests/dialect_verifier/lit/ref_pack_create_into_no_pack",
        ],
    },
    DialectOp {
        name: "lit.ref_pack_concat",
        entry: "R3265",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ref_pack_concat_of_nothing",
            "tests/dialect_verifier/lit/ref_pack_concat_operand_type",
            "tests/dialect_verifier/lit/ref_pack_concat_into_no_pack",
        ],
    },
    DialectOp {
        name: "lit.ownership_mark_initialized",
        entry: "R3266",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ownership_mark_initialized_place_missing",
            "tests/dialect_verifier/lit/ownership_mark_initialized_of_no_place",
        ],
    },
    DialectOp {
        name: "lit.ownership_mark_destroyed",
        entry: "R3266",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ownership_mark_destroyed_of_no_place",
            "tests/dialect_verifier/lit/ownership_mark_destroyed_place_missing",
        ],
    },
    DialectOp {
        name: "mojito.destroy",
        entry: "R3266",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/destroy_of_no_place",
            "tests/dialect_verifier/mojito/destroy_place_missing",
        ],
    },
    DialectOp {
        name: "mojito.pointer_take",
        entry: "R3266",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/pointer_take_element_missing",
            "tests/dialect_verifier/mojito/pointer_take_in_a_lowered_body",
        ],
    },
    DialectOp {
        name: "mojito.pointer_destroy",
        entry: "R3266",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/pointer_destroy_element_missing",
            "tests/dialect_verifier/mojito/pointer_destroy_in_a_lowered_body",
        ],
    },
    DialectOp {
        name: "mojito.loans_establish",
        entry: "R3265",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/loans_establish_loans_missing",
            "tests/dialect_verifier/mojito/loans_establish_operand_extra",
            "tests/dialect_verifier/mojito/loans_establish_into_no_slot",
            "tests/dialect_verifier/mojito/loans_establish_of_no_place",
            "tests/dialect_verifier/mojito/loans_establish_interior_below_no_slot",
        ],
    },
    DialectOp {
        name: "mojito.interiors_invalidate",
        entry: "R3265",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/interiors_invalidate_origin_missing",
            "tests/dialect_verifier/mojito/interiors_invalidate_spares_no_slot",
            "tests/dialect_verifier/mojito/interiors_invalidate_below_no_slot",
        ],
    },
];

/// One registered op.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialectOp {
    /// The op's name, `dialect.mnemonic`.
    pub name: &'static str,
    /// The roadmap entry that added it.
    pub entry: &'static str,
    /// The tests that refuse its malformed shapes, each a case with an
    /// `.error` file by its path from the workspace root
    /// (`tests/dialect_verifier/kgen/variant_get_index_missing`), or a
    /// `#[test] fn` by its path from the crate root
    /// (`tests/dialect_verifier/pop/load_result_type`).
    /// Only an op no Mojito dialect declares, which carries no Mojito
    /// rule, names none.
    pub malformed_tests: &'static [&'static str],
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};

    /// The name of each type a `#[pliron_type]` of this crate declares,
    /// sorted.
    pub fn declared_types() -> Vec<String> {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut names = BTreeSet::new();
        for source in crate_sources(&src, &src.join("inventory.rs")) {
            for declared in source.split("#[pliron_type(").skip(1) {
                let name = declared.split('"').nth(1).expect("a type names itself");
                assert!(names.insert(name.to_string()), "`{name}` is declared twice");
            }
        }
        names.into_iter().collect()
    }

    #[test]
    fn every_registered_op_names_its_entry() {
        for op in DIALECT_OPS {
            assert!(op.entry.starts_with('R'), "{op:?}");
            assert!(op.name.contains('.'), "{op:?}");
        }
    }

    /// Each entry names an op a registered context holds, once.
    #[test]
    fn every_entry_is_a_registered_op() {
        let mut ctx = registered_context();
        let mut seen = HashSet::new();
        for op in DIALECT_OPS {
            assert!(seen.insert(op.name), "{} has two entries", op.name);
            assert!(
                is_registered_op(&mut ctx, op.name),
                "{} names no registered op",
                op.name
            );
        }
    }

    /// Each op a Mojito dialect registers has an entry, and each entry in
    /// a Mojito dialect is an op this crate declares. Pliron 0.20.0 lists
    /// no dialect's ops, so the candidates are the whole string literals of
    /// this crate's source, `DIALECT_OPS`'s own file left out, that name a
    /// registered op of a dialect in `DIALECTS`: every `#[pliron_op]`, and
    /// every macro that declares one, spells its name as such a literal.
    #[test]
    fn every_registered_op_has_an_entry() {
        let mut ctx = registered_context();
        let mut declared = BTreeSet::new();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for source in crate_sources(&src, &src.join("inventory.rs")) {
            for piece in source.split('"') {
                if in_mojito_dialect(piece) && is_registered_op(&mut ctx, piece) {
                    declared.insert(piece.to_string());
                }
            }
        }
        let entries: BTreeSet<_> = DIALECT_OPS
            .iter()
            .map(|op| op.name)
            .filter(|name| in_mojito_dialect(name))
            .map(str::to_string)
            .collect();
        let unlisted: Vec<_> = declared.difference(&entries).collect();
        assert!(
            unlisted.is_empty(),
            "registered without an entry: {unlisted:?}"
        );
        let unseen: Vec<_> = entries.difference(&declared).collect();
        assert!(
            unseen.is_empty(),
            "entries no op of this crate names: {unseen:?}"
        );
    }

    /// Each op of a Mojito dialect names a malformed-op test, and each
    /// test an op names is a refused case of `tests/dialect_verifier/` or a
    /// `#[test] fn` of the module its path names.
    #[test]
    fn every_op_names_its_malformed_op_tests() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for op in DIALECT_OPS {
            assert_eq!(
                op.malformed_tests.is_empty(),
                !in_mojito_dialect(op.name),
                "{} names {:?}",
                op.name,
                op.malformed_tests
            );
            for path in op.malformed_tests {
                assert!(
                    is_malformed_test(root, path),
                    "{} names `{path}`, no refused case and no `#[test] fn` of the crate",
                    op.name
                );
            }
        }
    }

    fn registered_context() -> pliron::context::Context {
        let mut ctx = pliron::context::Context::new();
        crate::register(&mut ctx).unwrap();
        ctx
    }

    /// Whether `name` is a registered op: a name with no op fails as
    /// unregistered before any op's own parser runs.
    fn is_registered_op(ctx: &mut pliron::context::Context, name: &str) -> bool {
        use pliron::operation::Operation;
        use pliron::parsable::parse_from_str;

        parse_from_str(Operation::top_level_parser(), ctx, name).map_or_else(
            |error| !error.to_string().contains("Unregistered"),
            |_| true,
        )
    }

    /// Whether `name` is `dialect.mnemonic` for a dialect in `DIALECTS`.
    fn in_mojito_dialect(name: &str) -> bool {
        name.split_once('.').is_some_and(|(dialect, mnemonic)| {
            crate::DIALECTS.contains(&dialect)
                && !mnemonic.is_empty()
                && mnemonic
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
        })
    }

    /// Whether `path` is a refused case of the workspace `tests/`, a
    /// `.mlir` with its `.error`, or a test of the crate at `root`
    /// ([`is_test_fn`]).
    fn is_malformed_test(root: &std::path::Path, path: &str) -> bool {
        if !path.starts_with("tests/dialect_verifier/") {
            return is_test_fn(&root.join("src"), path);
        }
        let case = root.join("../..").join(path);
        ["mlir", "error"]
            .iter()
            .all(|extension| case.with_extension(extension).is_file())
    }

    /// Whether `path`, `module::…::name` from the crate root under `src`,
    /// is a `#[test] fn name` of that module: its own file, or a `mod`
    /// written inline in an ancestor's file.
    fn is_test_fn(src: &std::path::Path, path: &str) -> bool {
        let Some((module, name)) = path.rsplit_once("::") else {
            return false;
        };
        let segments: Vec<_> = module.split("::").collect();
        let source = (1..=segments.len()).rev().find_map(|depth| {
            let (file, inline) = segments.split_at(depth);
            let stem = src.join(file.join("/"));
            let text = std::fs::read_to_string(stem.with_extension("rs"))
                .or_else(|_| std::fs::read_to_string(stem.join("mod.rs")))
                .ok()?;
            inline
                .iter()
                .all(|module| text.contains(&format!("mod {module} {{")))
                .then_some(text)
        });
        source.is_some_and(|text| {
            text.match_indices(&format!("fn {name}()"))
                .any(|(at, _)| text[..at].trim_end().ends_with("#[test]"))
        })
    }

    /// The text of every `.rs` file under `dir` but `skip`.
    fn crate_sources(dir: &std::path::Path, skip: &std::path::Path) -> Vec<String> {
        let mut sources = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources.extend(crate_sources(&path, skip));
            } else if path.extension().is_some_and(|ext| ext == "rs") && path != skip {
                sources.push(std::fs::read_to_string(&path).unwrap());
            }
        }
        sources
    }
}
