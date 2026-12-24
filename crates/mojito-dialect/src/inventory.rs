//! The closed op registry: which dialect op stands for each MIR form, and
//! the named refusal for a form no op holds.
//!
//! [`instruction_family`] and [`terminator_family`] are exhaustive matches
//! over `MirInstr` and `MirTerm`, so a new MIR form does not compile until
//! the registry places it. Every form `lit_lowered_mir`'s own bodies hold
//! has an op, and so does each variable slot, place, reference, loan,
//! destruction, and ownership-marker form a body keeps until
//! `lower-lit`; a form `lit_lowered_mir` never
//! holds, or one no verified body holds, is refused by name as such
//! ([`refusal`]). [`registered_part`] cuts a body down to the forms
//! that have ops, the window a census and the tests round-trip.

use std::collections::{BTreeSet, HashSet};

use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_ir::Reg;
use mojito_mir::mir::text::{instruction_mnemonic, terminator_mnemonic};
use mojito_mir::mir::verify::{instruction_operand_regs, instruction_result_regs};
use mojito_mir::mir::{
    MirBlock, MirFunction, MirInstr, MirTerm, instruction_regions, instruction_regions_mut,
    terminator_regs,
};
use mojito_types::types::Ty;

/// Every op the dialects register, with its dialect, the MIR form it
/// stands for, and the entry that added it.
pub const DIALECT_OPS: &[DialectOp] = &[
    DialectOp {
        name: "builtin.module",
        form: "a program (`MirProgram`)",
        entry: "R3048",
        malformed_tests: &[],
    },
    DialectOp {
        name: "kgen.generator",
        form: "a function body and its declaration",
        entry: "R3048",
        malformed_tests: &[
            "kgen::ops::tests::a_generator_block_disagreeing_with_its_function_type_is_refused",
            "kgen::ops::tests::a_generator_with_two_blocks_is_refused",
            "kgen::ops::tests::a_generator_without_a_signature_or_a_level_is_refused",
            "kgen::ops::tests::a_generator_outside_a_module_is_refused",
            "tests/dialect_verifier/kgen/generator_error_slot_out_of_range",
        ],
    },
    DialectOp {
        name: "kgen.func",
        form: "a concrete function body",
        entry: "R3184",
        malformed_tests: &[
            "kgen::ops::tests::a_func_block_disagreeing_with_its_signature_is_refused",
            "kgen::ops::tests::a_func_with_a_parameter_list_is_refused",
            "kgen::ops::tests::a_func_with_two_blocks_is_refused",
            "kgen::ops::tests::a_func_without_a_signature_or_a_level_is_refused",
            "kgen::ops::tests::a_func_outside_a_module_is_refused",
        ],
    },
    DialectOp {
        name: "kgen.extern_generator",
        form: "a function declaration without a body",
        entry: "R3048",
        malformed_tests: &["kgen::ops::tests::an_extern_generator_takes_its_signature_values"],
    },
    DialectOp {
        name: "hlcf.return",
        form: "`return`",
        entry: "R3048",
        malformed_tests: &["kgen::ops::tests::returns_are_checked"],
    },
    DialectOp {
        name: "lit.trait_decl",
        form: "a trait declaration",
        entry: "R3078",
        malformed_tests: &[
            "tests/dialect_verifier/lit/trait_decl_holds_another_op",
            "tests/dialect_verifier/lit/trait_decl_outside_a_module",
            "tests/dialect_verifier/lit/trait_decl_params_missing",
            "tests/dialect_verifier/lit/trait_decl_parents_missing",
            "tests/dialect_verifier/lit/trait_decl_symbol_missing",
        ],
    },
    DialectOp {
        name: "lit.fn",
        form: "a trait declaration's requirement",
        entry: "R3078",
        malformed_tests: &[
            "tests/dialect_verifier/lit/fn_argument_missing",
            "tests/dialect_verifier/lit/fn_facts_missing",
            "tests/dialect_verifier/lit/fn_function_type",
            "tests/dialect_verifier/lit/fn_outside_a_trait",
            "tests/dialect_verifier/lit/fn_raises",
            "tests/dialect_verifier/lit/fn_source_name_missing",
            "tests/dialect_verifier/lit/fn_with_a_body",
        ],
    },
    DialectOp {
        name: "lit.struct_decl",
        form: "a struct declaration",
        entry: "R3077",
        malformed_tests: &[
            "tests/dialect_verifier/lit/struct_decl_canonical_trait_missing",
            "tests/dialect_verifier/lit/struct_decl_conditions_missing",
            "tests/dialect_verifier/lit/struct_decl_convention_missing",
            "tests/dialect_verifier/lit/struct_decl_facts_missing",
            "tests/dialect_verifier/lit/struct_decl_holds_another_op",
            "tests/dialect_verifier/lit/struct_decl_linear_type_error_msg_missing",
            "tests/dialect_verifier/lit/struct_decl_outside_a_module",
            "tests/dialect_verifier/lit/struct_decl_params_missing",
            "tests/dialect_verifier/lit/struct_decl_symbol_missing",
        ],
    },
    DialectOp {
        name: "lit.struct_field",
        form: "a struct declaration's field",
        entry: "R3077",
        malformed_tests: &[
            "tests/dialect_verifier/lit/struct_field_name_missing",
            "tests/dialect_verifier/lit/struct_field_outside_a_struct",
            "tests/dialect_verifier/lit/struct_field_type_missing",
        ],
    },
    DialectOp {
        name: "lit.alias_decl",
        form: "a struct declaration's associated type or value",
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
        form: "a struct's synthesized conformance answer and witness table for one trait",
        entry: "R3077",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/conformance_holds_another_op",
            "tests/dialect_verifier/kgen/conformance_outside_a_struct",
            "tests/dialect_verifier/kgen/conformance_trait_missing",
        ],
    },
    DialectOp {
        name: "kgen.witness",
        form: "one witness table entry",
        entry: "R3077",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/witness_member_missing",
            "tests/dialect_verifier/kgen/witness_outside_a_conformance",
            "tests/dialect_verifier/kgen/witness_requirement_missing",
        ],
    },
    DialectOp {
        name: "hlcf.if",
        form: "`if`",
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
        form: "`if.elifcond.yield`",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/hlcf/if_elifcond_yield_condition_missing",
            "tests/dialect_verifier/hlcf/if_elifcond_yield_outside_a_condition",
        ],
    },
    DialectOp {
        name: "hlcf.yield",
        form: "`yield`",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/hlcf/yield_operand_missing",
            "tests/dialect_verifier/hlcf/yield_operand_type",
            "tests/dialect_verifier/hlcf/yield_reference_mutability",
        ],
    },
    DialectOp {
        name: "hlcf.loop",
        form: "`loop`",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/loop_operand_type"],
    },
    DialectOp {
        name: "hlcf.break",
        form: "`break`",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/hlcf/break_label_unknown",
            "tests/dialect_verifier/hlcf/break_outside_a_loop",
        ],
    },
    DialectOp {
        name: "hlcf.continue",
        form: "`continue`",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/continue_outside_a_loop"],
    },
    DialectOp {
        name: "hlcf.match",
        form: "`match`",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/match_case_missing"],
    },
    DialectOp {
        name: "hlcf.match_next",
        form: "`match.next`",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/match_next_outside_a_case"],
    },
    DialectOp {
        name: "hlcf.match_complete",
        form: "`match.complete`",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/match_complete_operand_extra"],
    },
    DialectOp {
        name: "hlcf.comptime_if",
        form: "`comptime.if`",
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
        form: "`comptime.yield`",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/comptime_yield_operand_extra"],
    },
    DialectOp {
        name: "hlcf.comptime_for",
        form: "`comptime.for`",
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
        form: "`comptime.for.break`",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/comptime_for_break_outside_a_comptime_for"],
    },
    DialectOp {
        name: "hlcf.comptime_for_continue",
        form: "`comptime.for.continue`",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/hlcf/comptime_for_continue_outside_a_comptime_for",
        ],
    },
    DialectOp {
        name: "hlcf.unreachable",
        form: "`unreachable`",
        entry: "R3049",
        malformed_tests: &["tests/dialect_verifier/hlcf/unreachable_outside_a_function"],
    },
    DialectOp {
        name: "lit.try",
        form: "`try`",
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
        form: "`try.yield`",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/lit/try_yield_in_an_if",
            "tests/dialect_verifier/lit/try_yield_outside_a_try",
        ],
    },
    DialectOp {
        name: "lit.try_raise",
        form: "`try.raise`",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/lit/try_raise_handler_out_of_range",
            "tests/dialect_verifier/lit/try_raise_label_unknown",
            "tests/dialect_verifier/lit/try_raise_operand_extra",
        ],
    },
    DialectOp {
        name: "lit.error_return",
        form: "`error_return`",
        entry: "R3049",
        malformed_tests: &[
            "tests/dialect_verifier/lit/error_return_in_a_function_that_does_not_raise",
            "tests/dialect_verifier/lit/error_return_operand_extra",
        ],
    },
    DialectOp {
        name: "kgen.call",
        form: "`call`",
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
        form: "`call.indirect`",
        entry: "R3052",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/call_indirect_of_a_struct",
            "tests/dialect_verifier/kgen/call_indirect_instantiated_contract_missing",
            "tests/dialect_verifier/kgen/call_indirect_parameters",
        ],
    },
    DialectOp {
        name: "kgen.call_param",
        form: "`call.param`",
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
        form: "`call.method`",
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
        form: "`const`",
        entry: "R3053",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/param_constant_value_is_no_expression",
            "tests/dialect_verifier/kgen/param_constant_result_type",
            "tests/dialect_verifier/kgen/param_constant_string_result_type",
            "tests/dialect_verifier/kgen/param_constant_index_result_type",
            "tests/dialect_verifier/kgen/param_constant_generator_result_type",
            "tests/dialect_verifier/kgen/param_constant_name_list_of_no_strings",
        ],
    },
    DialectOp {
        name: "mojito.literal_materialize",
        form: "`literal.materialize`",
        entry: "R3053",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/literal_materialize_to_a_struct",
            "tests/dialect_verifier/mojito/literal_materialize_of_no_literal",
        ],
    },
    DialectOp {
        name: "mojito.store_to_mem",
        form: "`store_to_mem`",
        entry: "R3053",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/store_to_mem_into_no_reference",
            "tests/dialect_verifier/mojito/store_to_mem_referent_type",
        ],
    },
    DialectOp {
        name: "kgen.is_run_in_comptime_interpreter",
        form: "`is_run_in_comptime_interpreter`",
        entry: "R3053",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/is_run_in_comptime_interpreter_result_type",
        ],
    },
    DialectOp {
        name: "kgen.source_loc",
        form: "`kgen.source_loc`",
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
        form: "`pop.stack_allocation`",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/pop/stack_allocation_count",
            "tests/dialect_verifier/pop/stack_allocation_into_no_pointer",
            "tests/dialect_verifier/pop/stack_allocation_count_missing",
        ],
    },
    DialectOp {
        name: "pop.stack_alloc_lifetime_start",
        form: "`pop.stack_alloc.lifetime.start`",
        entry: "R3119",
        malformed_tests: &[
            "tests/dialect_verifier/pop/stack_alloc_lifetime_start_of_no_allocation",
            "tests/dialect_verifier/pop/stack_alloc_lifetime_start_of_an_unmarked_allocation",
        ],
    },
    DialectOp {
        name: "pop.stack_alloc_lifetime_end",
        form: "`pop.stack_alloc.lifetime.end`",
        entry: "R3119",
        malformed_tests: &[
            "tests/dialect_verifier/pop/stack_alloc_lifetime_end_names_an_allocation_twice",
        ],
    },
    DialectOp {
        name: "pop.load",
        form: "`pop.load`",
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
        form: "`pop.store`",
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
        form: "`kgen.struct.gep`",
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
        form: "`array.gep`",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/pop/array_gep_into_no_array",
            "tests/dialect_verifier/pop/array_gep_index_type",
            "tests/dialect_verifier/pop/array_gep_result_type",
        ],
    },
    DialectOp {
        name: "pop.pointer_bitcast",
        form: "`pointer.bitcast`",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/pop/pointer_bitcast_between_kinds",
            "tests/dialect_verifier/pop/pointer_bitcast_mutability",
        ],
    },
    DialectOp {
        name: "pop.global_constant",
        form: "`pop.global_constant`",
        entry: "R3200",
        malformed_tests: &[
            "tests/dialect_verifier/pop/global_constant_value_missing",
            "tests/dialect_verifier/pop/global_constant_into_no_pointer",
            "tests/dialect_verifier/pop/global_constant_value_type",
        ],
    },
    DialectOp {
        name: "pop.variant_bitcast",
        form: "`pop.variant.bitcast`",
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
        form: "`pop.variant.discr_gep`",
        entry: "R3201",
        malformed_tests: &[
            "tests/dialect_verifier/pop/variant_discr_gep_of_no_variant",
            "tests/dialect_verifier/pop/variant_discr_gep_result_signed",
            "tests/dialect_verifier/pop/variant_discr_gep_result_vector",
        ],
    },
    DialectOp {
        name: "mojito.variant_tag",
        form: "`variant.tag`",
        entry: "R3201",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/variant_tag_of_no_variant",
            "tests/dialect_verifier/mojito/variant_tag_result_type",
        ],
    },
    DialectOp {
        name: "kgen.variant_create",
        form: "`variant.make`",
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
        form: "`variant.is`",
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
        form: "`variant.get`",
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
        form: "`variant.take`",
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
        form: "`variant.copy`",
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
        form: "`pointer.convert` from a reference to its pointer",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ref_to_pointer_of_no_reference",
            "tests/dialect_verifier/lit/ref_to_pointer_result_type",
        ],
    },
    DialectOp {
        name: "mojito.pointer_convert",
        form: "any other `pointer.convert`",
        entry: "R3054",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/pointer_convert_of_no_address",
            "tests/dialect_verifier/mojito/pointer_convert_of_a_reference_to_its_pointer",
        ],
    },
    DialectOp {
        name: "kgen.struct_create",
        form: "`struct.create`, and `tuple.make` with its `mojito.tuple_make`",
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
        form: "`struct.extract`",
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
        form: "`kgen.struct.concat`",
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
        form: "`kgen.struct.load_indirect`",
        entry: "R3055",
        malformed_tests: &[
            "tests/dialect_verifier/kgen/struct_load_indirect_of_no_struct",
            "tests/dialect_verifier/kgen/struct_load_indirect_of_no_pointers",
            "tests/dialect_verifier/kgen/struct_load_indirect_result_type",
        ],
    },
    DialectOp {
        name: "mojito.field_get",
        form: "`field.get`",
        entry: "R3055",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/field_get_name_missing",
            "tests/dialect_verifier/mojito/field_get_of_no_struct",
        ],
    },
    DialectOp {
        name: "mojito.closure_make",
        form: "`closure.make`",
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
        form: "`binary +` over lanes",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/add_of_no_lanes",
            "tests/dialect_verifier/pop/add_of_two_types",
        ],
    },
    DialectOp {
        name: "pop.sub",
        form: "`binary -` over lanes",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/sub_of_no_lanes"],
    },
    DialectOp {
        name: "pop.mul",
        form: "`binary *` over lanes",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/mul_of_no_lanes"],
    },
    DialectOp {
        name: "pop.div",
        form: "`binary /` over lanes",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/div_of_no_lanes"],
    },
    DialectOp {
        name: "pop.floordiv",
        form: "`binary //` over lanes",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/floordiv_of_no_lanes",
            "tests/dialect_verifier/pop/floordiv_fastmath",
        ],
    },
    DialectOp {
        name: "pop.shl",
        form: "`binary <<` over lanes",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/shl_of_no_lanes",
            "tests/dialect_verifier/pop/shl_of_floats",
        ],
    },
    DialectOp {
        name: "pop.shr",
        form: "`binary >>` over lanes",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/shr_of_no_lanes"],
    },
    DialectOp {
        name: "pop.simd_and",
        form: "`binary &` over lanes",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/simd_and_of_no_lanes"],
    },
    DialectOp {
        name: "pop.simd_or",
        form: "`binary |` over lanes",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/simd_or_of_no_lanes"],
    },
    DialectOp {
        name: "pop.simd_xor",
        form: "`binary ^` over lanes",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/simd_xor_of_no_lanes"],
    },
    DialectOp {
        name: "pop.cmp",
        form: "a compare `binary` over lanes",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/cmp_predicate_missing",
            "tests/dialect_verifier/pop/cmp_of_no_lanes",
            "tests/dialect_verifier/pop/cmp_result_type",
        ],
    },
    DialectOp {
        name: "pop.neg",
        form: "`unary -` over lanes",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/neg_of_no_lanes"],
    },
    DialectOp {
        name: "pop.rem",
        form: "`pop rem`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/rem_of_no_lanes"],
    },
    DialectOp {
        name: "pop.abs",
        form: "`pop abs`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/abs_of_no_lanes"],
    },
    DialectOp {
        name: "pop.round",
        form: "`pop round`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/round_of_no_lanes"],
    },
    DialectOp {
        name: "pop.floor",
        form: "`pop floor`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/floor_of_no_lanes"],
    },
    DialectOp {
        name: "pop.ceil",
        form: "`pop ceil`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/ceil_of_no_lanes"],
    },
    DialectOp {
        name: "pop.trunc",
        form: "`pop trunc`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/trunc_of_no_lanes"],
    },
    DialectOp {
        name: "pop.fma",
        form: "`pop fma`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/fma_of_no_lanes"],
    },
    DialectOp {
        name: "pop.max",
        form: "`pop max`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/max_of_no_lanes"],
    },
    DialectOp {
        name: "pop.min",
        form: "`pop min`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/min_of_no_lanes"],
    },
    DialectOp {
        name: "pop.string_size",
        form: "`pop string.size`",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/string_size_result_type",
            "tests/dialect_verifier/pop/string_size_operand_type",
        ],
    },
    DialectOp {
        name: "pop.string_address",
        form: "`pop string.address`",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/string_address_result_type",
            "tests/dialect_verifier/pop/string_address_operand_type",
        ],
    },
    DialectOp {
        name: "pop.dtype_to_ui8",
        form: "`pop dtype.to_ui8`",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/dtype_to_ui8_operand_type",
            "tests/dialect_verifier/pop/dtype_to_ui8_result_type",
        ],
    },
    DialectOp {
        name: "pop.dtype_from_ui8",
        form: "`pop dtype.from_ui8`",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/dtype_from_ui8_result_type",
            "tests/dialect_verifier/pop/dtype_from_ui8_operand_type",
        ],
    },
    DialectOp {
        name: "pop.pointer_to_index",
        form: "`pop pointer_to_index`",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/pointer_to_index_operand_type",
            "tests/dialect_verifier/pop/pointer_to_index_result_type",
        ],
    },
    DialectOp {
        name: "pop.offset",
        form: "`pop offset`",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/offset_of_no_pointer",
            "tests/dialect_verifier/pop/offset_index_type",
            "tests/dialect_verifier/pop/offset_result_type",
        ],
    },
    DialectOp {
        name: "pop.cast_to_builtin",
        form: "`builtin.cast` to a builtin type",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/cast_to_builtin_result_type"],
    },
    DialectOp {
        name: "pop.cast_from_builtin",
        form: "`builtin.cast` from a builtin type",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/pop/cast_from_builtin_operand_type"],
    },
    DialectOp {
        name: "pop.select",
        form: "`select`",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/pop/select_condition_type",
            "tests/dialect_verifier/pop/select_of_two_types",
        ],
    },
    DialectOp {
        name: "index.add",
        form: "`binary +` over `index`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/add_of_no_index"],
    },
    DialectOp {
        name: "index.sub",
        form: "`binary -` over `index`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/sub_of_no_index"],
    },
    DialectOp {
        name: "index.mul",
        form: "`binary *` over `index`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/mul_of_no_index"],
    },
    DialectOp {
        name: "index.divs",
        form: "`binary /` over `index`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/divs_of_no_index"],
    },
    DialectOp {
        name: "index.and",
        form: "`binary &` over `index`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/and_of_no_index"],
    },
    DialectOp {
        name: "index.shrs",
        form: "`binary >>` over `index`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/index/shrs_of_no_index"],
    },
    DialectOp {
        name: "index.cmp",
        form: "a compare `binary` over `index`, or an unsigned `pop` compare",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/index/cmp_predicate_missing",
            "tests/dialect_verifier/index/cmp_operand_type",
            "tests/dialect_verifier/index/cmp_result_type",
        ],
    },
    DialectOp {
        name: "mojito.not",
        form: "`unary not`",
        entry: "R3056",
        malformed_tests: &["tests/dialect_verifier/mojito/not_of_no_condition"],
    },
    DialectOp {
        name: "mojito.operator_call",
        form: "a resolved `binary`",
        entry: "R3056",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/operator_call_operator_missing",
            "tests/dialect_verifier/mojito/operator_call_operator_unknown",
        ],
    },
    DialectOp {
        name: "mojito.scalar_truth",
        form: "`scalar.cast` to `Bool`",
        entry: "R3365",
        malformed_tests: &["tests/dialect_verifier/mojito/scalar_truth_result_type"],
    },
    DialectOp {
        name: "mojito.value_copy",
        form: "`value.copy`",
        entry: "R3057",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/value_copy_member_in_a_lowered_body",
            "tests/dialect_verifier/mojito/value_copy_result_type",
        ],
    },
    DialectOp {
        name: "mojito.value_move",
        form: "`value.move`",
        entry: "R3057",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/value_move_member_in_a_lowered_body",
            "tests/dialect_verifier/mojito/value_move_result_type",
        ],
    },
    DialectOp {
        name: "mojito.drop_reg",
        form: "`drop.reg`",
        entry: "R3057",
        malformed_tests: &["tests/dialect_verifier/mojito/drop_reg_member_in_a_lowered_body"],
    },
    DialectOp {
        name: "pop.array_create",
        form: "`array.create`",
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
        form: "`array.repeat`",
        entry: "R3059",
        malformed_tests: &[
            "tests/dialect_verifier/pop/array_repeat_into_no_array",
            "tests/dialect_verifier/pop/array_repeat_of_nothing",
            "tests/dialect_verifier/pop/array_repeat_operand_type",
        ],
    },
    DialectOp {
        name: "pop.array_get",
        form: "`array.get`",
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
        form: "`array.replace`",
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
        form: "`value.rebind`",
        entry: "R3060",
        malformed_tests: &["tests/dialect_verifier/kgen/rebind_operand_extra"],
    },
    DialectOp {
        name: "kgen.param_assert",
        form: "`comptime.assert`",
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
        form: "`simd.make` of one element",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/simd_splat_size",
            "tests/dialect_verifier/pop/simd_splat_operand_type",
        ],
    },
    DialectOp {
        name: "pop.cast",
        form: "`simd.cast`",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/cast_into_no_vector",
            "tests/dialect_verifier/pop/cast_width",
            "tests/dialect_verifier/pop/cast_into_addresses",
        ],
    },
    DialectOp {
        name: "pop.bitcast",
        form: "`simd.bitcast`",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/bitcast_into_addresses",
            "tests/dialect_verifier/pop/bitcast_size",
        ],
    },
    DialectOp {
        name: "pop.simd_shuffle",
        form: "`simd.shuffle` of two operands",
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
        form: "`simd.select`",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/simd_select_of_two_types",
            "tests/dialect_verifier/pop/simd_select_condition_type",
        ],
    },
    DialectOp {
        name: "pop.simd_extractelement",
        form: "`simd.extract`",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/simd_extractelement_of_no_vector",
            "tests/dialect_verifier/pop/simd_extractelement_position_type",
            "tests/dialect_verifier/pop/simd_extractelement_result_type",
        ],
    },
    DialectOp {
        name: "pop.simd_insertelement",
        form: "`simd.insert`",
        entry: "R3061",
        malformed_tests: &[
            "tests/dialect_verifier/pop/simd_insertelement_result_type",
            "tests/dialect_verifier/pop/simd_insertelement_operand_type",
            "tests/dialect_verifier/pop/simd_insertelement_position_type",
        ],
    },
    DialectOp {
        name: "pop.simd_reduce_and",
        form: "`simd.reduce and`",
        entry: "R3061",
        malformed_tests: &["tests/dialect_verifier/pop/simd_reduce_and_of_floats"],
    },
    DialectOp {
        name: "pop.simd_reduce_or",
        form: "`simd.reduce or`",
        entry: "R3061",
        malformed_tests: &["tests/dialect_verifier/pop/simd_reduce_or_result_type"],
    },
    DialectOp {
        name: "pop.atomic_rmw",
        form: "`atomic rmw.*`",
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
        form: "`atomic cmpxchg` and `atomic cmpxchg.weak`",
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
        form: "`atomic fence`",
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
        form: "`external_call`",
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
        form: "`llvm.intrinsic`",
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
        form: "no MIR form: a value one lowering pass converted, read by an op a later pass converts",
        entry: "R3186",
        malformed_tests: &["reconcile_unrealized_casts::tests::a_cast_of_no_result_is_refused"],
    },
    DialectOp {
        name: "mojito.trap_if",
        form: "no MIR form: a run-time check a lowering pass writes, whose trap block `lower-control-flow` shares",
        entry: "R3219",
        malformed_tests: &[
            "mojito::trap::tests::a_trap_on_another_condition_is_refused",
            "mojito::trap::tests::a_trap_without_its_category_is_refused",
        ],
    },
    DialectOp {
        name: "lit.var_decl",
        form: "a variable slot that is no parameter, which a body keeps until `lower-memory`",
        entry: "R3264",
        malformed_tests: &[
            "tests/dialect_verifier/lit/var_decl_var_missing",
            "tests/dialect_verifier/lit/var_decl_into_no_reference",
            "tests/dialect_verifier/lit/var_decl_outside_a_generator",
        ],
    },
    DialectOp {
        name: "mojito.var_declare",
        form: "`var.declare`",
        entry: "R3264",
        malformed_tests: &["tests/dialect_verifier/mojito/var_declare_of_no_slot"],
    },
    DialectOp {
        name: "lit.ref_load",
        form: "`var.use` that copies or borrows, `place.load`, and `ref.read`",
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
        form: "`var.use` that moves or forwards, and `place.move`",
        entry: "R3264",
        malformed_tests: &[
            "tests/dialect_verifier/lit/load_consume_through_no_reference",
            "tests/dialect_verifier/lit/load_consume_of_a_copy",
            "tests/dialect_verifier/lit/load_consume_use_of_no_slot",
        ],
    },
    DialectOp {
        name: "lit.ref_store",
        form: "`var.store`, `place.store`, and `ref.write`",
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
        form: "a place's field, tuple element, or parameter-indexed field step",
        entry: "R3264",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ref_struct_ger_of_two_elements",
            "tests/dialect_verifier/lit/ref_struct_ger_through_no_reference",
        ],
    },
    DialectOp {
        name: "mojito.ref_project",
        form: "a place's subscript, variant payload, or rebind step",
        entry: "R3264",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/ref_project_step_missing",
            "tests/dialect_verifier/mojito/ref_project_through_no_reference",
            "tests/dialect_verifier/mojito/ref_project_index_missing",
        ],
    },
    DialectOp {
        name: "mojito.storage_get",
        form: "`index.get` of compiler-private storage",
        entry: "R3264",
        malformed_tests: &["tests/dialect_verifier/mojito/storage_get_intrinsic_missing"],
    },
    DialectOp {
        name: "mojito.ref_make",
        form: "`ref.make`",
        entry: "R3265",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/ref_make_place_missing",
            "tests/dialect_verifier/mojito/ref_make_of_no_place",
            "tests/dialect_verifier/mojito/ref_make_into_no_reference",
        ],
    },
    DialectOp {
        name: "lit.ownership_use",
        form: "`lifetime.keep_alive`",
        entry: "R3265",
        malformed_tests: &["tests/dialect_verifier/lit/ownership_use_of_no_slot"],
    },
    DialectOp {
        name: "lit.ref_pack_create",
        form: "`lit.ref.pack.create`",
        entry: "R3265",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ref_pack_create_operand_type",
            "tests/dialect_verifier/lit/ref_pack_create_into_no_pack",
        ],
    },
    DialectOp {
        name: "lit.ref_pack_concat",
        form: "`lit.ref.pack.concat`",
        entry: "R3265",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ref_pack_concat_of_nothing",
            "tests/dialect_verifier/lit/ref_pack_concat_operand_type",
            "tests/dialect_verifier/lit/ref_pack_concat_into_no_pack",
        ],
    },
    DialectOp {
        name: "lit.ownership_mark_initialized",
        form: "`ownership.mark_initialized`",
        entry: "R3266",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ownership_mark_initialized_place_missing",
            "tests/dialect_verifier/lit/ownership_mark_initialized_of_no_place",
        ],
    },
    DialectOp {
        name: "lit.ownership_mark_destroyed",
        form: "`ownership.mark_destroyed`, and `consume.var`",
        entry: "R3266",
        malformed_tests: &[
            "tests/dialect_verifier/lit/ownership_mark_destroyed_of_no_place",
            "tests/dialect_verifier/lit/ownership_mark_destroyed_place_missing",
        ],
    },
    DialectOp {
        name: "mojito.destroy",
        form: "`drop.var` and `drop.place`",
        entry: "R3266",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/destroy_of_no_place",
            "tests/dialect_verifier/mojito/destroy_place_missing",
        ],
    },
    DialectOp {
        name: "mojito.pointer_take",
        form: "`pointer.take`",
        entry: "R3266",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/pointer_take_element_missing",
            "tests/dialect_verifier/mojito/pointer_take_in_a_lowered_body",
        ],
    },
    DialectOp {
        name: "mojito.pointer_destroy",
        form: "`pointer.destroy`",
        entry: "R3266",
        malformed_tests: &[
            "tests/dialect_verifier/mojito/pointer_destroy_element_missing",
            "tests/dialect_verifier/mojito/pointer_destroy_in_a_lowered_body",
        ],
    },
    DialectOp {
        name: "mojito.loans_establish",
        form: "`loans.establish`",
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
        form: "`interiors.invalidate`",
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
    /// The MIR form it stands for.
    pub form: &'static str,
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

/// Whether an op stands for a MIR form, or the form is one
/// `lit_lowered_mir` never holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// Stands for an op this crate registers ([`DIALECT_OPS`]).
    Registered,
    /// A form `lower-memory` or the pipeline before it removes, which
    /// `lit_lowered_mir`'s own bodies never hold (the note's §Census).
    Absent,
    /// A form no verified body holds: a subscript naming its accessor,
    /// which the emitter builds as that accessor's call, as
    /// upstream's parser emits `a[i]` as the call of `__getitem__`.
    Rewritten,
}

/// The program a module shadows.
///
/// It is `lit_lowered_mir`, each body a `kgen.generator`, MIR before
/// `lower-memory`, each body a `kgen.generator` that may keep its variable
/// slots, or the lowered concrete program, each body a `kgen.func`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shadow {
    Elaborated,
    Parametric,
    Concrete,
}

/// The family of `instruction`.
///
/// Every form `lit_lowered_mir`'s own bodies hold is registered: the
/// region instructions, the calls, the constants, the memory ops, the
/// aggregate ops, the scalar ops, the lifecycle ops, the storage
/// destroy, the array ops, the compile-time ops, the SIMD ops, the atomics, the
/// external calls, and the LLVM intrinsic calls. So are the variable
/// slots, the places, the storage reads, the references, the reference
/// packs, the keep-alives, and the loan markers a body keeps until
/// `lower-memory`, and the scalar truth tests it keeps until `lower-lit`.
pub const fn instruction_family(instruction: &MirInstr) -> Family {
    match instruction {
        MirInstr::If { .. }
        | MirInstr::Loop { .. }
        | MirInstr::Match { .. }
        | MirInstr::ComptimeIf { .. }
        | MirInstr::ComptimeFor { .. }
        | MirInstr::Try { .. }
        | MirInstr::Call { .. }
        | MirInstr::CallIndirect { .. }
        | MirInstr::MethodCall { .. }
        | MirInstr::CallParam { .. }
        | MirInstr::Const { .. }
        | MirInstr::MaterializeLiteral { .. }
        | MirInstr::SourceLoc { .. }
        | MirInstr::IsRunInComptimeInterpreter { .. }
        | MirInstr::StoreToMem { .. }
        | MirInstr::StackAllocation { .. }
        | MirInstr::StackAllocLifetimeStart { .. }
        | MirInstr::StackAllocLifetimeEnd { .. }
        | MirInstr::PopLoad { .. }
        | MirInstr::PopStore { .. }
        | MirInstr::StructGep { .. }
        | MirInstr::ArrayGep { .. }
        | MirInstr::PointerBitcast { .. }
        | MirInstr::PointerConvert { .. }
        | MirInstr::GlobalConstant { .. }
        | MirInstr::VariantBitcast { .. }
        | MirInstr::VariantDiscrGep { .. }
        | MirInstr::VariantTag { .. }
        | MirInstr::MakeVariant { .. }
        | MirInstr::VariantIs { .. }
        | MirInstr::VariantGet { .. }
        | MirInstr::VariantTake { .. }
        | MirInstr::VariantCopy { .. }
        | MirInstr::MakeStruct { .. }
        | MirInstr::StructExtract { .. }
        | MirInstr::GetField { .. }
        | MirInstr::StructConcat { .. }
        | MirInstr::LoadIndirect { .. }
        | MirInstr::MakeClosure { .. }
        | MirInstr::UnOp { .. }
        | MirInstr::BinOp { .. }
        | MirInstr::Pop { .. }
        | MirInstr::ScalarCast { .. }
        | MirInstr::BuiltinCast { .. }
        | MirInstr::Select { .. }
        | MirInstr::CopyValue { .. }
        | MirInstr::MoveValue { .. }
        | MirInstr::Drop { .. }
        | MirInstr::MakeArray { .. }
        | MirInstr::ArrayRepeat { .. }
        | MirInstr::ArrayGet { .. }
        | MirInstr::ArrayReplace { .. }
        | MirInstr::Rebind { .. }
        | MirInstr::ComptimeAssert { .. }
        | MirInstr::MakeSimd { .. }
        | MirInstr::SimdCast { .. }
        | MirInstr::SimdBitcast { .. }
        | MirInstr::SimdShuffle { .. }
        | MirInstr::SimdSelect { .. }
        | MirInstr::SimdExtract { .. }
        | MirInstr::SimdInsert { .. }
        | MirInstr::SimdReduce { .. }
        | MirInstr::Atomic { .. }
        | MirInstr::ExternalCall { .. }
        | MirInstr::CallLlvmIntrinsic { .. }
        | MirInstr::DeclareVar { .. }
        | MirInstr::DefVar { .. }
        | MirInstr::UseVar { .. }
        | MirInstr::LoadPlace { .. }
        | MirInstr::Store { .. }
        | MirInstr::MovePlace { .. }
        | MirInstr::MakeTuple { .. }
        | MirInstr::Index { call: None, .. }
        | MirInstr::MakeRef { .. }
        | MirInstr::ReadRef { .. }
        | MirInstr::WriteRef { .. }
        | MirInstr::KeepAlive { .. }
        | MirInstr::MakeRefPack { .. }
        | MirInstr::ConcatRefPack { .. }
        | MirInstr::EstablishLoans { .. }
        | MirInstr::InvalidateInteriors { .. }
        | MirInstr::PointerStorageTake { .. }
        | MirInstr::PointerStorageDestroy { .. }
        | MirInstr::DropVar { .. }
        | MirInstr::ConsumeVar { .. }
        | MirInstr::DropPlace { .. }
        | MirInstr::MarkInitialized { .. }
        | MirInstr::MarkDestroyed { .. } => Family::Registered,
        MirInstr::Index { call: Some(_), .. }
        | MirInstr::MultiIndex { .. }
        | MirInstr::MultiSet { .. } => Family::Rewritten,
        MirInstr::StoreRef { .. } | MirInstr::Unsupported(_) => Family::Absent,
    }
}

/// The family of `terminator`: every terminator is registered.
pub const fn terminator_family(terminator: &MirTerm) -> Family {
    match terminator {
        MirTerm::Return(_)
        | MirTerm::TryYield(_)
        | MirTerm::Yield(_)
        | MirTerm::ElifCond { .. }
        | MirTerm::Break { .. }
        | MirTerm::Continue { .. }
        | MirTerm::ComptimeYield(_)
        | MirTerm::ComptimeBreak(_)
        | MirTerm::ComptimeContinue(_)
        | MirTerm::MatchNext(_)
        | MirTerm::MatchComplete(_)
        | MirTerm::TryRaise { .. }
        | MirTerm::ErrorReturn
        | MirTerm::Unreachable => Family::Registered,
    }
}

/// Why `instruction` has no op: `lit_lowered_mir` never holds it.
pub fn instruction_refusal(instruction: &MirInstr) -> String {
    refusal(
        instruction_mnemonic(instruction),
        instruction_family(instruction),
    )
}

/// Why `terminator` has no op, as [`instruction_refusal`] says it.
pub fn terminator_refusal(terminator: &MirTerm) -> String {
    refusal(
        terminator_mnemonic(terminator),
        terminator_family(terminator),
    )
}

/// Why `instruction` has no op in a body of the program `shadow` names.
///
/// It is [`instruction_refusal`] for `lit_lowered_mir`. The lowered concrete
/// program's bodies hold forms the elaborator and `lower-memory` leave, so
/// there an absent form is one no op holds in a concrete body.
pub fn shadow_refusal(instruction: &MirInstr, shadow: Shadow) -> String {
    let mnemonic = instruction_mnemonic(instruction);
    match (shadow, instruction_family(instruction)) {
        (Shadow::Concrete, Family::Absent) => {
            format!("`{mnemonic}` has no dialect op in a concrete body")
        }
        (_, family) => refusal(mnemonic, family),
    }
}

/// The named refusal of the MIR form `mnemonic` of `family`.
pub fn refusal(mnemonic: &str, family: Family) -> String {
    match family {
        Family::Absent => format!("`{mnemonic}` is never in `lit_lowered_mir`'s own bodies"),
        Family::Rewritten => {
            format!("`{mnemonic}` names its accessor, whose call it is in every verified body")
        }
        Family::Registered => format!("`{mnemonic}` has a dialect op"),
    }
}

/// The registered part of `function`, the body of `name`, or `None` when
/// it reads an untyped register nothing kept defines.
///
/// It is the body with every instruction whose family is not
/// [`Family::Registered`] removed, at every depth, and each register a
/// kept instruction or terminator reads that nothing kept defines made a
/// trailing entry register, typed from `reg_types` and passed by value.
/// Its declaration among `declarations` widens to match, a trailing
/// required by-value parameter per added entry register, as the body's
/// signature is its declaration's ([`mojito_checked::declarations::Signature`]).
pub fn registered_part(
    name: &str,
    function: &MirFunction,
    declarations: &mut Declarations,
) -> Option<MirFunction> {
    let mut part = function.clone();
    retain_registered(&mut part.body);
    let mut defined: HashSet<u32> = part.entry_regs.iter().map(|reg| reg.0).collect();
    let mut read = Vec::new();
    registers_of(&part.body, &mut defined, &mut read);
    let added: BTreeSet<u32> = read
        .into_iter()
        .map(|reg| reg.0)
        .filter(|reg| !defined.contains(reg))
        .collect();
    let added = added
        .into_iter()
        .map(|reg| Some((reg, function.reg_types.get(&reg)?.clone())))
        .collect::<Option<Vec<_>>>()?;
    if added.is_empty() {
        return Some(part);
    }
    let mut declaration = declarations
        .function(name)
        .cloned()
        .unwrap_or_else(|| undeclared(name));
    widen(&mut declaration, &added);
    let keyword_collector = declaration.kw_variadic.is_some();
    match declarations
        .functions
        .iter_mut()
        .find(|own| own.lowered_name == name)
    {
        Some(own) => *own = declaration,
        None => declarations.functions.push(declaration),
    }
    // The keyword collector binds the last slot, past the added ones.
    let at = part
        .entry_regs
        .len()
        .saturating_sub(usize::from(keyword_collector));
    part.entry_regs
        .splice(at..at, added.iter().map(|(reg, _)| Reg(*reg)));
    part.n_params = part.entry_regs.len();
    Some(part)
}

/// Remove from `block`, at every depth, each instruction no op stands for.
fn retain_registered(block: &mut MirBlock) {
    block
        .instrs
        .retain(|instruction| instruction_family(instruction) == Family::Registered);
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            retain_registered(region);
        }
    }
}

/// The registers `block`'s instructions define, into `defined`, and those
/// its instructions and terminators read, into `read`, at every depth.
fn registers_of(block: &MirBlock, defined: &mut HashSet<u32>, read: &mut Vec<Reg>) {
    let mut results = Vec::new();
    for instruction in &block.instrs {
        results.clear();
        instruction_result_regs(instruction, &mut results);
        defined.extend(results.iter().map(|reg| reg.0));
        instruction_operand_regs(instruction, read);
        for region in instruction_regions(instruction) {
            registers_of(region, defined, read);
        }
    }
    read.extend(terminator_regs(&block.term));
}

/// The declaration of the undeclared body `name`, the module
/// initializer's signature: no parameters, a `None` result, and no raise.
fn undeclared(name: &str) -> FunctionDeclaration {
    FunctionDeclaration::positional(name, [], Ty::none())
}

/// Widen `declaration` by a trailing required by-value parameter per
/// register of `added`, named `%r{n}` and typed as it is: each binds the
/// slot past every one it declared but the keyword collector, which
/// trails every argument, its positional collector pinned where it was.
fn widen(declaration: &mut FunctionDeclaration, added: &[(u32, Ty)]) {
    let layout = declaration.call_layout();
    declaration.variadic_index = declaration.variadic.as_ref().and(layout.variadic);
    for (reg, ty) in added {
        declaration.param_names.push(format!("%r{reg}"));
        declaration.param_types.push(ty.clone());
        declaration.defaults.push(None);
        declaration.required.push(true);
        declaration.param_conventions.push(None);
        declaration.ref_params.push(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_ir::{LoopLabel, Reg};
    use mojito_mir::mir::text::TERMINATOR_MNEMONICS;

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

    /// Each terminator mnemonic has exactly one family, and every one is
    /// registered.
    #[test]
    fn terminators_partition() {
        let terminators = [
            MirTerm::Return(None),
            MirTerm::TryYield(Vec::new()),
            MirTerm::Yield(Vec::new()),
            MirTerm::ElifCond {
                cond: Reg(0),
                values: Vec::new(),
            },
            MirTerm::Break {
                label: Some(LoopLabel(0)),
                values: Vec::new(),
            },
            MirTerm::Continue {
                label: None,
                values: Vec::new(),
            },
            MirTerm::ComptimeYield(Vec::new()),
            MirTerm::ComptimeBreak(Vec::new()),
            MirTerm::ComptimeContinue(Vec::new()),
            MirTerm::MatchNext(Vec::new()),
            MirTerm::MatchComplete(Vec::new()),
            MirTerm::TryRaise {
                label: mojito_ir::TryLabel(0),
                handler: 0,
                values: Vec::new(),
            },
            MirTerm::ErrorReturn,
            MirTerm::Unreachable,
        ];
        let mnemonics: Vec<_> = terminators.iter().map(terminator_mnemonic).collect();
        assert_eq!(mnemonics, TERMINATOR_MNEMONICS);
        for terminator in &terminators {
            assert_eq!(terminator_family(terminator), Family::Registered);
        }
        assert_eq!(
            terminator_refusal(&MirTerm::Unreachable),
            "`unreachable` has a dialect op"
        );
    }

    #[test]
    fn refusals_name_their_form() {
        assert_eq!(
            refusal("atomic", Family::Registered),
            "`atomic` has a dialect op"
        );
        assert_eq!(
            refusal("var.use", Family::Absent),
            "`var.use` is never in `lit_lowered_mir`'s own bodies"
        );
        let unsupported = MirInstr::Unsupported("probe".into());
        assert_eq!(instruction_family(&unsupported), Family::Absent);
        assert_eq!(
            shadow_refusal(&unsupported, Shadow::Concrete),
            "`unsupported` has no dialect op in a concrete body"
        );
        assert_eq!(
            shadow_refusal(&unsupported, Shadow::Elaborated),
            instruction_refusal(&unsupported)
        );
        let multi = MirInstr::MultiIndex {
            dest: Reg(1),
            object: Reg(0),
            args: Vec::new(),
            call: None,
        };
        assert_eq!(instruction_family(&multi), Family::Rewritten);
        assert_eq!(
            instruction_refusal(&multi),
            "`index.multi` names its accessor, whose call it is in every verified body"
        );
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
