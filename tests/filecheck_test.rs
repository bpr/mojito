//! The matcher the tests under `tests/emission/` read their checks with, held
//! to what LLVM 23's `FileCheck` answers on the same checks and input.

mod filecheck;

use filecheck::check;

#[track_caller]
fn accepts(checks: &str, input: &str) {
    if let Err(error) = check(checks, "CHECK", input) {
        panic!("{error}");
    }
}

/// Refused, by a report holding `reason`.
#[track_caller]
fn refuses(checks: &str, input: &str, reason: &str) {
    let error = check(checks, "CHECK", input).expect_err("the checks hold");
    assert!(error.contains(reason), "{error}");
}

#[test]
fn a_check_matches_in_order_anywhere_in_a_line() {
    accepts("# CHECK: b\n# CHECK: d", "a b\nc d\n");
    refuses("# CHECK: d\n# CHECK: b", "a b\nc d\n", "not found");
}

#[test]
fn two_checks_match_apart_in_one_line() {
    accepts("# CHECK: x\n# CHECK: x", "x x\n");
    refuses("# CHECK: x\n# CHECK: x", "x\n", "not found");
}

#[test]
fn runs_of_blanks_match_one() {
    accepts("# CHECK: a   b", "a \t b\n");
}

#[test]
fn a_regex_stays_within_its_line() {
    refuses("# CHECK: a{{.*}}b", "a\nb\n", "not found");
    refuses("# CHECK: a{{[^x]*}}b", "a\nb\n", "not found");
}

#[test]
fn a_greedy_pattern_before_a_capture_gives_back_what_it_needs() {
    // The `{{.*}}` crosses the later `, `, and the search comes back to the
    // one before the captured value.
    let input = "v = make\nstore (p, v), at, 3\n";
    accepts(
        "# CHECK: [[V:[a-z]+]] = make\n# CHECK: store ({{.*}}, [[V]])",
        input,
    );
    accepts(
        "# CHECK: [[V:[a-z]+]] = make\n# CHECK: store ({{[^,]*}}, [[V]])",
        input,
    );
}

#[test]
fn a_captured_text_is_read_literally() {
    accepts(
        "# CHECK: [[V:.*]] =\n# CHECK: use [[V]]",
        "a.b =\nuse a.b\n",
    );
    refuses(
        "# CHECK: [[V:.*]] =\n# CHECK: use [[V]]",
        "a.b =\nuse axb\n",
        "not found",
    );
}

#[test]
fn a_capture_may_hold_a_class() {
    accepts(
        "# CHECK: [[V:[a-z]+[0-9]]] =\n# CHECK: [[V]];",
        "ab1 =\nab1;\n",
    );
}

#[test]
fn a_later_definition_replaces_a_name() {
    accepts(
        "# CHECK: def [[V:.]]\n# CHECK: use [[V]]\n# CHECK: def [[V:.]]\n# CHECK: use [[V]]",
        "def a\nuse a\ndef b\nuse b\n",
    );
}

#[test]
fn a_not_is_bounded_by_the_checks_around_it() {
    let checks = "# CHECK: a\n# CHECK-NOT: x\n# CHECK: b";
    accepts(checks, "x\na\nb\nx\n");
    refuses(checks, "a\nx\nb\n", "excluded");
}

#[test]
fn a_not_first_or_last_reaches_the_end_of_the_input() {
    refuses("# CHECK-NOT: x\n# CHECK: a", "x\na\n", "excluded");
    refuses("# CHECK: a\n# CHECK-NOT: x", "a\nb\nx\n", "excluded");
    accepts("# CHECK-NOT: x\n# CHECK: a", "a\nx\n");
}

#[test]
fn a_not_reads_a_name_defined_before_it() {
    let checks = "# CHECK: [[V:.]] = make\n# CHECK-NOT: drop [[V]]";
    accepts(checks, "a = make\ndrop b\n");
    refuses(checks, "a = make\ndrop a\n", "excluded");
}

#[test]
fn a_label_bounds_the_checks_before_and_after_it() {
    let checks = "# CHECK-LABEL: fn a\n# CHECK: x\n# CHECK-LABEL: fn b\n# CHECK: y";
    accepts(checks, "fn a\nx\nfn b\ny\n");
    refuses(checks, "fn a\nfn b\nx\ny\n", "not found");
    refuses(checks, "fn a\nx\ny\nfn b\n", "not found");
    refuses(checks, "fn a\nx\n", "no such label");
}

#[test]
fn a_label_bounds_a_not_before_it() {
    let checks = "# CHECK-LABEL: fn a\n# CHECK-NOT: x\n# CHECK-LABEL: fn b\n# CHECK: x";
    accepts(checks, "fn a\nfn b\nx\n");
    refuses(checks, "fn a\nx\nfn b\nx\n", "excluded");
}

#[test]
fn a_count_is_at_least_that_many() {
    let checks = "# CHECK-COUNT-2: x";
    accepts(checks, "x\nx\n");
    accepts(checks, "x\nx\nx\n");
    refuses(checks, "x\n", "not found");
    refuses(
        "# CHECK-COUNT-2: x\n# CHECK-NOT: x",
        "x\nx\nx\n",
        "excluded",
    );
}

#[test]
fn a_dag_group_matches_in_any_order_and_apart() {
    accepts("# CHECK-DAG: b\n# CHECK-DAG: a\n# CHECK: c", "a\nb\nc\n");
    accepts("# CHECK-DAG: x\n# CHECK-DAG: x", "x\nx\n");
    refuses("# CHECK-DAG: x\n# CHECK-DAG: x", "x\n", "not found");
    refuses(
        "# CHECK-DAG: b\n# CHECK-DAG: a\n# CHECK: a",
        "a\nb\n",
        "not found",
    );
}

#[test]
fn a_not_divides_a_dag_group() {
    let checks = "# CHECK-DAG: a\n# CHECK-NOT: x\n# CHECK-DAG: b";
    accepts(checks, "a\nb\n");
    refuses(checks, "a\nx\nb\n", "excluded");
    refuses(checks, "b\na\n", "not found");
}

#[test]
fn a_next_matches_on_the_next_line_alone() {
    let checks = "# CHECK: a\n# CHECK-NEXT: b";
    accepts(checks, "a\nb\n");
    refuses(checks, "a b\nc\n", "ended on line 1");
    refuses(checks, "a\nc\nb\n", "ended on line 1");
    refuses("# CHECK-NEXT: b", "a\nb\n", "no check before it");
}

#[test]
fn a_same_matches_on_the_same_line_alone() {
    let checks = "# CHECK: a\n# CHECK-SAME: b";
    accepts(checks, "a b\n");
    refuses(checks, "a\nb\n", "ended on line 1");
}

#[test]
fn a_next_follows_a_label() {
    accepts("# CHECK-LABEL: fn a\n# CHECK-NEXT: x", "fn a\nx\n");
}

#[test]
fn a_name_no_check_defines_is_refused() {
    refuses("# CHECK: [[V]]", "V\n", "not defined");
}

#[test]
fn a_name_read_in_the_pattern_defining_it_is_refused() {
    // LLVM's matches a repeated text here; the matcher's regexes do not.
    refuses(
        "# CHECK: [[V:.]] [[V]]",
        "a a\n",
        "read where it is defined",
    );
    refuses(
        "# CHECK: [[V:.]]\n# CHECK: [[V:.]] [[V]]",
        "a\nb b\n",
        "read where it is defined",
    );
}

#[test]
fn a_suffix_that_is_no_directive_is_refused() {
    // LLVM's ignores the line.
    refuses("# CHECK: a\n# CHECK-NXT: b", "a\n", "no directive");
}

#[test]
fn checks_of_another_prefix_are_not_read() {
    refuses("# OTHER: a\n# MY-CHECK: a", "a\n", "no check is spelled");
    assert_eq!(check("# OTHER: a\n# CHECK: b", "OTHER", "a\n"), Ok(()));
}
