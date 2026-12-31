//! Phase 4 — ownership (move) analysis tests.
//!
//! `check_ownership` runs after type-checking and models Mojo's move semantics: a
//! value transferred with `^` may not be used again. These tests cover the
//! positive cases (a move is fine if the value isn't used afterward, or is
//! reinitialized) and the violations (use-after-move, conditional move); the
//! file fixtures under `assets/ownership_error/` and `assets/ownership_ok/`
//! run per-file in `tests/corpus_test.rs` (`ownership_error::*` /
//! `ownership_ok::*`).

use mojito::{Compiler, CompilerError, OwnershipError, check, check_ownership, elaborate};

/// Parse `source` with the bundled library linked, since `print`, `Bool`,
/// and `StringLiteral` are its declarations, as upstream's prelude's are.
fn parse(source: &str) -> Result<Vec<mojito::ast::Stmt>, mojito::module::ModuleError> {
    mojito::link_source(source, std::path::Path::new("snippet.mojo"))
}

/// Elaborate and type-check `src` (the production stage order), then run the
/// ownership analysis.
fn own(src: &str) -> Result<(), OwnershipError> {
    let program = parse(src).expect("parse error");
    let program = elaborate(program).expect("comptime error");
    check(&program).expect("type error");
    check_ownership(&program)
}

/// The ownership verdict of the whole linked pipeline (`Compiler`), for
/// programs that import the bundled standard library.
fn own_linked(src: &str) -> Result<(), OwnershipError> {
    match Compiler::default()
        .compile_source(src, std::path::Path::new("/tmp/mojito_own_linked.mojo"))
    {
        Ok(_) => Ok(()),
        Err(CompilerError::Ownership(error)) => Err(error),
        Err(other) => panic!("expected an ownership verdict, got {other}"),
    }
}

#[test]
fn ownership_reports_invalid_unchecked_input_instead_of_panicking() {
    let program = parse("def main():\n    print(missing)\n").expect("parse error");
    let program = elaborate(program).expect("comptime error");
    let result = check_ownership(&program);
    assert!(
        matches!(
            &result,
            Err(OwnershipError::InvalidInput(message)) if message.contains("missing")
        ),
        "got {result:?}"
    );
}

#[test]
fn pointer_loan_permits_owner_writes_while_live() {
    // A pointer's loan names its origin and excludes nothing: the owner is
    // assigned while the pointer lives, as the pin runs it.
    let src = "def main():\n    var x = 1\n    var p = Pointer(to=x)\n    x = 5\n    print(p[0])\n";
    assert!(own(src).is_ok(), "{:?}", own(src));
}

#[test]
fn pointer_loans_are_shared_aliases() {
    // Two live `Pointer(to=owner)` loans coexist (a pointer is not an
    // exclusive borrow), and neither excludes a write to the owner, as the
    // pin runs both.
    let ok = "def main():\n    var x = 1\n    var p = Pointer(to=x)\n    var q = Pointer(to=x)\n    print(p[0] + q[0])\n";
    assert!(own_linked(ok).is_ok(), "{:?}", own_linked(ok));
    let write = "def main():\n    var x = 1\n    var p = Pointer(to=x)\n    var q = Pointer(to=x)\n    x = 5\n    print(p[0] + q[0])\n";
    assert!(own_linked(write).is_ok(), "{:?}", own_linked(write));
}

#[test]
fn pointer_loan_through_a_copy_excludes_no_owner_write() {
    // A copy of a pointer carries its loan, which excludes no write to the
    // owner, as the pin runs it.
    let src = "def main():\n    var x = 1\n    var p = Pointer(to=x)\n    var q = p\n    x = 5\n    print(q[0])\n";
    assert!(own(src).is_ok(), "{:?}", own(src));
}

#[test]
fn owner_move_while_pointer_live_is_rejected() {
    // The stable-pointer deref substitutes the owner place, so the post-move
    // access surfaces as a use-after-move on the owner; a handle-carried
    // pointer would surface the same invalidation as a loan conflict.
    let src = "@fieldwise_init\nstruct Cell:\n    var n: Int\n\ndef main():\n    var cell = Cell(1)\n    var p = Pointer(to=cell.n)\n    var moved = cell^\n    print(p[0])\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::UseAfterMove { .. } | OwnershipError::LoanConflict { .. })
    ));
}

#[test]
fn pointer_aggregate_loan_excludes_no_owner_write() {
    // The aggregate carries its pointer's loan, which excludes no write to
    // the owner: the pin prints `41`.
    let src = "@fieldwise_init\nstruct Borrowed[origin: Origin]:\n    var ptr: Pointer[Int, Self.origin]\n\ndef main():\n    var value = 40\n    var b = Borrowed(Pointer(to=value))\n    value += 1\n    print(b.ptr[0])\n";
    assert!(own_linked(src).is_ok(), "{:?}", own_linked(src));
}

#[test]
fn dead_pointer_releases_its_owner_loan() {
    let src = "def main():\n    var x = 1\n    var p = Pointer(to=x)\n    p[0] = 2\n    x = 5\n    print(x)\n";
    assert!(own(src).is_ok());
}

#[test]
fn variant_payload_reference_is_invalidated_when_the_tag_changes() {
    // The payload reference names `origin_of(value)._get_owned_interior[
    // "value"]`, as upstream's `__getitem_param__` declares, so the `mut self`
    // `set` stales it and its later use is rejected, as at the pin.
    let src = "from std.utils import Variant\n\ndef main():\n    var value = Variant[Int, String](7)\n    ref payload = value[Int]\n    value.set[String](\"changed\")\n    print(payload)\n";
    assert!(matches!(
        own_linked(src),
        Err(OwnershipError::InvalidatedInteriorReference { reference, origin, .. })
            if reference == "payload" && origin == "value[\"value\"]"
    ));
}

#[test]
fn list_interior_references_allow_reads_direct_writes_and_overlap() {
    let src = "def main():\n    var values: List[Int] = [10, 20, 30]\n    ref first = values[0]\n    ref same = values[0]\n    print(len(values))\n    same += 1\n    values[0] = 77\n    print(first, same)\n";
    assert!(own_linked(src).is_ok());
}

#[test]
fn a_reborrow_derives_permission_from_its_parent_reference() {
    let src = "def main():\n    var value = 40\n    ref first = value\n    ref second = first\n    second += 2\n    print(value)\n";
    assert!(own_linked(src).is_ok());
}

#[test]
fn structural_list_mutation_invalidates_an_old_element_generation() {
    let src = "def main():\n    var values: List[Int] = [10, 20, 30]\n    ref first = values[0]\n    values.append(40)\n    print(first)\n";
    match own(src) {
        Err(OwnershipError::InvalidatedInteriorReference {
            reference,
            origin,
            span,
            invalidated_at,
        }) => {
            assert_eq!(reference, "first");
            assert_eq!(origin, "values[\"element\"]");
            assert!(src[span.span.0..span.span.1].contains("first"));
            assert!(src[invalidated_at.span.0..invalidated_at.span.1].contains("append"));
        }
        other => panic!("expected stale List element generation, got {other:?}"),
    }
}

#[test]
fn a_view_variable_carries_the_generation_of_the_value_stored_last() {
    let reassigned = "def main():\n    var l: List[Int] = [1]\n    var s = l[0:1]\n    l.append(2)\n    s = l[0:2]\n    print(s[1])\n";
    assert!(own_linked(reassigned).is_ok());

    let reassigned_in_loop = "def main():\n    var l: List[Int] = [1]\n    var s = l[0:1]\n    for i in range(3):\n        l.append(i)\n        s = l[0:len(l)]\n    print(s[1])\n";
    assert!(own_linked(reassigned_in_loop).is_ok());

    let reassigned_on_one_path = "def main():\n    var l: List[Int] = [1]\n    var s = l[0:1]\n    l.append(2)\n    if len(l) > 5:\n        s = l[0:2]\n    print(s[0])\n";
    assert!(matches!(
        own_linked(reassigned_on_one_path),
        Err(OwnershipError::InvalidatedInteriorReference { reference, .. }) if reference == "s"
    ));

    let mutated_after_reassignment = "def main():\n    var l: List[Int] = [1]\n    var s = l[0:1]\n    l.append(2)\n    s = l[0:2]\n    l.append(3)\n    print(s[1])\n";
    assert!(matches!(
        own_linked(mutated_after_reassignment),
        Err(OwnershipError::InvalidatedInteriorReference { reference, .. }) if reference == "s"
    ));
}

#[test]
fn structural_list_mutation_invalidates_a_borrowed_iterator_generation() {
    let source = "def main():\n    var values: List[Int] = [1, 2, 3, 4]\n    for value in values:\n        print(value)\n        if value == 1:\n            values.append(5)\n";
    assert!(matches!(
        own(source),
        Err(OwnershipError::InvalidatedInteriorReference { reference, origin, .. })
            if reference.starts_with("$iter") && origin == "values[\"element\"]"
    ));

    let no_later_use = "def main():\n    var values: List[Int] = [1, 2, 3, 4]\n    for value in values:\n        values.append(5)\n        break\n";
    assert!(
        own(no_later_use).is_ok(),
        "an invalidated iterator may be discarded without reading through it"
    );
}

#[test]
fn replacing_a_collection_invalidates_its_old_interiors() {
    let src = "def main():\n    var values: List[Int] = [10, 20, 30]\n    ref first = values[0]\n    values = [40, 50]\n    print(first)\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

#[test]
fn whole_replacement_through_reference_invalidates_nested_interiors() {
    let src = "def main():\n    var values: List[Int] = [1, 2]\n    ref whole = values\n    ref first = values[0]\n    whole = [3, 4]\n    print(first)\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

#[test]
fn unpack_replacement_of_a_collection_invalidates_its_old_interiors() {
    // An rvalue tuple gives its elements up, so a `List` element replaces a
    // collection through a tuple target without a copy, and a reference
    // into the old collection expires there, as at the pin.
    let src = "def main():\n    var values: List[Int] = [10, 20, 30]\n    var count = 0\n    var fresh: List[Int] = [40, 50]\n    ref first = values[0]\n    values, count = (fresh^, 2)\n    print(first, count)\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

#[test]
fn indexed_and_variant_payload_replacement_invalidate_nested_interiors() {
    let indexed = "def main():\n    var outer: List[List[Int]] = [[1, 2]]\n    ref first = outer[0][0]\n    outer[0] = [3, 4]\n    print(first)\n";
    assert!(matches!(
        own(indexed),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));

    let unpacked = "def main():\n    var outer: List[List[Int]] = [[1, 2]]\n    var count = 0\n    var fresh: List[Int] = [3, 4]\n    ref first = outer[0][0]\n    outer[0], count = (fresh^, 2)\n    print(first, count)\n";
    assert!(matches!(
        own(unpacked),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));

    // Writing a `Variant` payload through its type-keyed projection replaces
    // the payload, so references into the previous payload's interior expire.
    let variant = "from std.utils import Variant\n\ndef main():\n    var items: List[Int] = [1, 2]\n    var value = Variant[List[Int], String](items^)\n    ref first = value[List[Int]][0]\n    value[List[Int]] = [3, 4]\n    print(first)\n";
    assert!(matches!(
        own_linked(variant),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

#[test]
fn pointer_whole_replacement_invalidates_referent_interiors() {
    let src = "def main():\n    var values: List[Int] = [1, 2]\n    ref first = values[0]\n    var pointer = Pointer(to=values)\n    pointer[0] = [3, 4]\n    print(first)\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

#[test]
fn list_interior_invalidation_joins_across_control_flow() {
    let src = "def main():\n    var values: List[Int] = [10, 20, 30]\n    ref first = values[0]\n    if Bool(1):\n        values.append(40)\n    print(first)\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

#[test]
fn fresh_list_element_generation_after_mutation_is_valid() {
    let src = "def main():\n    var values: List[Int] = [10, 20, 30]\n    ref old = values[0]\n    print(old)\n    values.append(40)\n    ref fresh = values[3]\n    print(fresh)\n";
    assert!(own(src).is_ok());
}

#[test]
fn interior_invalidation_is_field_sensitive() {
    let src = "@fieldwise_init\nstruct Pair:\n    var left: List[Int]\n    var right: List[Int]\n\ndef main():\n    var pair = Pair([1], [2])\n    ref right = pair.right[0]\n    pair.left.append(3)\n    print(right)\n";
    assert!(own(src).is_ok());

    let src = "@fieldwise_init\nstruct Pair:\n    var left: List[Int]\n    var right: List[Int]\n\ndef main():\n    var pair = Pair([1], [2])\n    ref left = pair.left[0]\n    pair.left.append(3)\n    print(left)\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

#[test]
fn mutable_cross_call_invalidates_collection_interiors() {
    let src = "def alter(mut values: List[Int]):\n    values.append(4)\n\ndef main():\n    var values: List[Int] = [1, 2, 3]\n    ref first = values[0]\n    alter(values)\n    print(first)\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

#[test]
fn copied_interior_argument_is_read_before_mutable_call_invalidation() {
    let src = "def alter(mut values: List[Int], copied: Int):\n    values.append(copied)\n\ndef main():\n    var values: List[Int] = [1, 2]\n    ref first = values[0]\n    alter(values, first)\n";
    assert!(own(src).is_ok());
}

#[test]
fn explicit_interior_return_contract_preserves_the_full_receiver_path() {
    let src = "@fieldwise_init\nstruct Bucket:\n    var values: List[Int]\n    def at(ref self, index: Int) -> ref[origin_of(self.values)._get_owned_interior[\"element\"]] Int:\n        return self.values[index]\n\ndef main():\n    var bucket = Bucket([1, 2, 3])\n    ref first = bucket.at(0)\n    bucket.values.append(4)\n    print(first)\n";
    let result = own(src);
    assert!(
        matches!(
            &result,
            Err(OwnershipError::InvalidatedInteriorReference { origin, .. })
                if origin == "bucket.values[\"element\"]"
        ),
        "got {result:?}"
    );
}

#[test]
fn union_interior_return_allows_owner_reads_but_tracks_every_member() {
    let valid = "def choose(ref left: List[Int], ref right: List[Int], flag: Bool) -> ref[origin_of(left)._get_owned_interior[\"element\"], origin_of(right)._get_owned_interior[\"element\"]] Int:\n    if flag:\n        return left[0]\n    return right[0]\n\ndef main():\n    var left: List[Int] = [1]\n    var right: List[Int] = [2]\n    ref selected = choose(left, right, True)\n    print(len(left), len(right))\n    print(selected)\n";
    assert!(own(valid).is_ok());

    let invalid = "def choose(ref left: List[Int], ref right: List[Int], flag: Bool) -> ref[origin_of(left)._get_owned_interior[\"element\"], origin_of(right)._get_owned_interior[\"element\"]] Int:\n    if flag:\n        return left[0]\n    return right[0]\n\ndef main():\n    var left: List[Int] = [1]\n    var right: List[Int] = [2]\n    ref selected = choose(left, right, True)\n    right.append(3)\n    print(selected)\n";
    assert!(matches!(
        own(invalid),
        Err(OwnershipError::InvalidatedInteriorReference { origin, .. })
            if origin == "right[\"element\"]"
    ));
}

#[test]
fn forwarding_a_union_reference_preserves_every_interior_generation() {
    let src = "def element(ref values: List[Int]) -> ref[origin_of(values)._get_owned_interior[\"element\"]] Int:\n    return values[0]\n\ndef choose(ref left: Int, ref right: Int, flag: Bool) -> ref[left, right] Int:\n    if flag:\n        return left\n    else:\n        return right\n\ndef forward(ref value: Int) -> ref[value] Int:\n    return value\n\ndef main():\n    var left_values: List[Int] = [1, 10]\n    var right_values: List[Int] = [2, 20]\n    ref left = element(left_values)\n    ref right = element(right_values)\n    ref selected = choose(left, right, False)\n    ref forwarded = forward(selected)\n    right_values.append(3)\n    print(forwarded)\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::InvalidatedInteriorReference { origin, .. })
            if origin == "right_values[\"element\"]"
    ));
}

#[test]
fn mixed_union_return_keeps_its_interior_generation() {
    // The returned reference's ordinary owner names `plain` without
    // excluding a write to it, as at the pin; its interior part still stales
    // when `values` reallocates.
    let src = "def choose(ref plain: Int, ref values: List[Int], flag: Bool) -> ref[plain, origin_of(values)._get_owned_interior[\"element\"]] Int:\n    if flag:\n        return values[0]\n    return plain\n\ndef main():\n    var plain = 1\n    var values: List[Int] = [2]\n    ref selected = choose(plain, values, False)\n    plain = 9\n    print(selected)\n";
    assert!(own_linked(src).is_ok());
    let stale = src.replace("plain = 9", "values.append(3)");
    assert!(matches!(
        own_linked(&stale),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

#[test]
fn immutable_returned_reference_remains_a_shared_loan() {
    let src = "def borrow[origin: Origin[mut=False]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\ndef main():\n    var value = 1\n    ref alias = borrow(value)\n    print(value)\n    print(alias)\n";
    assert!(own(src).is_ok());
}

#[test]
fn read_only_subscript_contract_coexists_with_a_shared_field_loan() {
    let src = "def borrow[origin: Origin[mut=False]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\n@fieldwise_init\nstruct Box(Copyable, Movable):\n    var value: Int\n    def __getitem__(self, index: Int) -> Int:\n        return self.value + index\n\ndef main():\n    var box = Box(40)\n    ref alias = borrow(box.value)\n    print(box[2])\n    print(alias)\n";
    assert!(own_linked(src).is_ok());
}

/// A value a subscript returned borrows its receiver only through what its
/// own type borrows: a `String` nothing, a view the field it points into.
#[test]
fn a_returned_subscript_value_borrows_what_its_type_does() {
    let program = |bound: &str| {
        format!(
            r#"
struct View[o: ImmOrigin](Copyable):
    var p: Pointer[Int, Self.o]

    def __init__(out self, p: Pointer[Int, Self.o]):
        self.p = p


struct Pair[o: ImmOrigin](Copyable):
    var v: View[Self.o]
    var name: String

    def __init__(out self, p: Pointer[Int, Self.o]):
        self.v = View(p)
        self.name = "pair"


struct Box(Movable):
    var x: Int

    def __init__(out self):
        self.x = 7

    def __getitem__(self, i: String) -> String:
        return i + "!"

    def __getitem__(self, i: Int) -> View[origin_of(self.x)]:
        return View(Pointer(to=self.x))

    def __getitem__(self, i: Int, j: Int) -> Pair[origin_of(self.x)]:
        return Pair(Pointer(to=self.x))


def use[T: AnyType](x: T):
    pass


def main():
    var b = Box()
    ref r = {bound}
    var moved = b^
    use(r)
    print(moved.x)
"#
        )
    };
    let owned = own_linked(&program("b[\"a\"]"));
    assert!(owned.is_ok(), "got {owned:?}");
    for view in ["b[0]", "b[0, 1].v"] {
        assert!(own_linked(&program(view)).is_err(), "{view} was accepted");
    }
}

#[test]
fn mutable_subscript_receiver_runs_beside_a_live_field_reference() {
    let src = "def borrow[origin: Origin[mut=False]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\n@fieldwise_init\nstruct Box(Copyable, Movable):\n    var value: Int\n    def __getitem__(mut self, index: Int) -> Int:\n        self.value += index\n        return self.value\n\ndef main():\n    var box = Box(40)\n    ref alias = borrow(box.value)\n    print(box[2])\n    print(alias)\n";
    assert!(own_linked(src).is_ok());
}

#[test]
fn immutable_ref_subscript_argument_retains_a_read_place() {
    let src = "def borrow[origin: Origin[mut=False]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\n@fieldwise_init\nstruct Lookup(Copyable, Movable):\n    var offset: Int\n    def __getitem__[origin: Origin[mut=False]](\n        self, ref[origin] index: Int\n    ) -> Int:\n        return self.offset + index\n\ndef main():\n    var position = 2\n    ref alias = borrow(position)\n    var lookup = Lookup(40)\n    print(lookup[position])\n    print(alias)\n";
    assert!(own_linked(src).is_ok());
}

#[test]
fn dict_lookup_keeps_an_earlier_lookup_reference() {
    // A second lookup reads the dictionary; it invalidates no reference an
    // earlier lookup returned, as on the pin.
    let src = "def main() raises:\n    var values: Dict[String, Int] = {\"a\": 10}\n    ref first = values[\"a\"]\n    print(values[\"a\"])\n    print(first)\n";
    let result = own(src);
    assert!(result.is_ok(), "got {result:?}");
}

#[test]
fn dict_lookup_keeps_an_earlier_lookup_field_reference() {
    let src = "@fieldwise_init\nstruct Item(Copyable, Movable):\n    var value: Int\n\ndef main() raises:\n    var values: Dict[String, Item] = {\"a\": Item(10)}\n    ref field = values[\"a\"].value\n    print(values[\"a\"].value)\n    print(field)\n";
    let result = own(src);
    assert!(result.is_ok(), "got {result:?}");
}

#[test]
fn retained_subscript_reference_is_checked_after_later_argument_evaluation() {
    let src = "def mutate(mut values: List[Int]) -> Int:\n    values.append(3)\n    return 0\n\n@fieldwise_init\nstruct Reader:\n    var marker: Int\n    def __getitem__[origin: Origin[mut=False]](\n        self, ref[origin] first: Int, second: Int\n    ) -> Int:\n        return first + second\n\ndef main():\n    var values: List[Int] = [10, 20]\n    ref first = values[0]\n    var reader = Reader(0)\n    print(reader[first, mutate(values)])\n";
    let result = own_linked(src);
    assert!(
        matches!(
            &result,
            Err(OwnershipError::InvalidatedInteriorReference { reference, origin, .. })
                if reference == "first" && origin == "values[\"element\"]"
        ),
        "got {result:?}"
    );
}

#[test]
fn copied_subscript_argument_is_not_reread_after_later_argument_evaluation() {
    let src = "def mutate(mut values: List[Int]) -> Int:\n    values.append(3)\n    return 0\n\n@fieldwise_init\nstruct Reader:\n    var marker: Int\n    def __getitem__(self, first: Int, second: Int) -> Int:\n        return first + second\n\ndef main():\n    var values: List[Int] = [10, 20]\n    ref first = values[0]\n    var reader = Reader(0)\n    print(reader[first, mutate(values)])\n";
    assert!(own_linked(src).is_ok());
}

#[test]
fn raising_mutation_invalidates_on_the_try_path() {
    let src = "def alter(mut values: List[Int]) raises:\n    values.append(4)\n    raise Error(\"changed\")\n\ndef main():\n    var values: List[Int] = [1, 2, 3]\n    ref first = values[0]\n    try:\n        alter(values)\n    except error:\n        pass\n    print(first)\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

#[test]
fn returning_try_path_does_not_invalidate_the_fallthrough_path() {
    let src = "def main():\n    var values: List[Int] = [1, 2, 3]\n    ref first = values[0]\n    try:\n        if Bool(1):\n            values.append(4)\n            return\n    finally:\n        pass\n    print(first)\n";
    assert!(own(src).is_ok());
}

#[test]
fn handler_entry_excludes_nonraising_mutations_after_an_earlier_failure() {
    let src = "def fail() raises:\n    raise Error(\"stop\")\n\ndef main():\n    var values: List[Int] = [1, 2, 3]\n    ref first = values[0]\n    try:\n        fail()\n        values.append(4)\n    except error:\n        print(first)\n";
    assert!(own(src).is_ok());
}

#[test]
fn finally_checks_the_returning_path_before_it_exits() {
    let src = "def main():\n    var values: List[Int] = [1, 2, 3]\n    ref first = values[0]\n    try:\n        values.append(4)\n        return\n    finally:\n        print(first)\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

#[test]
fn nested_try_propagates_invalidated_state_to_an_outer_handler() {
    let src = "def alter(mut values: List[Int]) raises:\n    values.append(4)\n    raise Error(\"changed\")\n\ndef main():\n    var values: List[Int] = [1, 2, 3]\n    ref first = values[0]\n    try:\n        try:\n            alter(values)\n        finally:\n            pass\n    except error:\n        print(first)\n";
    assert!(matches!(
        own(src),
        Err(OwnershipError::InvalidatedInteriorReference { .. })
    ));
}

const THING: &str = "@fieldwise_init\nstruct Thing:\n    var x: Int\n\n";

#[test]
fn move_without_later_use_is_ok() {
    // Transferring a value is fine as long as the source isn't used afterward.
    let src = format!(
        "{THING}def main():\n    var a: Thing = Thing(1)\n    var b: Thing = a^\n    print(b.x)\n"
    );
    assert!(own(&src).is_ok());
}

#[test]
fn move_capture_consumes_the_source_at_the_nested_declaration() {
    let moved = "def main():\n    var values: List[Int] = [40]\n    def take() {var values^} -> Int:\n        return values[0]\n    print(values[0])\n";
    assert!(matches!(
        own(moved),
        Err(OwnershipError::UseAfterMove { .. })
    ));

    let no_later_use = "def main():\n    var values: List[Int] = [40]\n    def take() {var values^} -> Int:\n        return values[0]\n    print(take())\n";
    assert!(own(no_later_use).is_ok());
}

#[test]
fn unused_explicit_move_capture_still_consumes_the_source() {
    let source = "def main():\n    var values: List[Int] = [40]\n    def take() {var values^}:\n        pass\n    print(values[0])\n";
    assert!(matches!(
        own(source),
        Err(OwnershipError::UseAfterMove { .. })
    ));
}

#[test]
fn owned_iteration_consumes_the_source_collection() {
    let ok_source = format!(
        "{THING}def main():\n    var values: List[Thing] = [Thing(1), Thing(2)]\n    for var item in values^:\n        print(item.x)\n"
    );
    assert!(own(&ok_source).is_ok());

    let used_again = format!(
        "{THING}def main():\n    var values: List[Thing] = [Thing(1), Thing(2)]\n    for var item in values^:\n        print(item.x)\n    print(len(values))\n"
    );
    match own(&used_again) {
        Err(OwnershipError::UseAfterMove { .. }) => {}
        other => panic!("expected owned iteration to consume its source, got {other:?}"),
    }
}

#[test]
fn reassign_after_move_is_ok() {
    // A moved variable reinitialized before its next use is fine ("reinit").
    let src = format!(
        "{THING}def main():\n    var a: Thing = Thing(1)\n    var b: Thing = a^\n    a = Thing(2)\n    print(a.x)\n"
    );
    assert!(own(&src).is_ok());
}

#[test]
fn no_transfer_never_errors() {
    // Without `^`, nothing moves; ordinary value semantics are untouched.
    let src = "def main():\n    var a: Int = 1\n    var b: Int = a\n    print(a)\n    print(b)\n";
    assert!(own(src).is_ok());
}

#[test]
fn transferred_tuple_reverse_consumes_the_receiver() {
    let src = "def main():\n    var pair = Tuple(3, \"seven\")\n    var reversed = pair^.reverse()\n    print(reversed)\n    print(pair)\n";
    assert!(matches!(
        own_linked(src),
        Err(OwnershipError::UseAfterMove { .. })
    ));
}

#[test]
fn transferred_tuple_concat_consumes_both_operands() {
    let src = "def main():\n    var left = Tuple(3, \"seven\")\n    var right = Tuple(True)\n    var joined = left^.concat(right^)\n    print(joined)\n    print(right)\n";
    assert!(matches!(
        own_linked(src),
        Err(OwnershipError::UseAfterMove { .. })
    ));
}

#[test]
fn local_reference_loan_ends_at_last_use() {
    let src = "def main():\n    var value: Int = 1\n    ref alias = value\n    print(alias)\n    value = 2\n    print(value)\n";
    assert!(own(src).is_ok());
}

#[test]
fn local_reference_permits_owner_access_while_live() {
    // A `ref` binding names an origin, as upstream's does, rather than
    // borrowing its owner exclusively: a read, a write, a mutating call, or
    // a capture's write of the owner beside it, on either side of a CFG
    // join, all run at the pin.
    let sources = [
        "def main():\n    var value: Int = 1\n    ref alias = value\n    value = 2\n    print(alias)\n",
        "def main():\n    var value: Int = 1\n    ref alias = value\n    var a = value + 1\n    print(a, alias)\n",
        "def replace(mut value: Int):\n    value = 2\n\ndef main():\n    var value: Int = 1\n    ref alias = value\n    replace(value)\n    print(alias)\n",
        "def main():\n    var value: Int = 1\n    var flag: Bool = True\n    ref alias = value\n    if flag:\n        print(0)\n    value = 2\n    print(alias)\n",
        "def main():\n    var value = 1\n    def replace() {mut value}:\n        value = 2\n    ref alias = value\n    replace()\n    print(alias)\n",
        "def main():\n    var t = (1, 2)\n    ref a = t[0]\n    ref b = t[1]\n    print(a, b)\n",
    ];
    for src in sources {
        assert!(own_linked(src).is_ok(), "rejected: {src}");
    }
}

#[test]
fn local_reference_loans_are_field_sensitive() {
    let src = "@fieldwise_init\nstruct Pair:\n    var left: Int\n    var right: Int\n\ndef main():\n    var pair = Pair(1, 2)\n    ref alias = pair.left\n    pair.right = 3\n    print(alias)\n";
    assert!(own(src).is_ok());
}

#[test]
fn callable_capture_effects_invalidate_live_views() {
    // A `Span` of a list names the list's interior origin, as upstream's
    // does, so a call of an indirect downward funarg that writes the list
    // invalidates the live view, as at the pin.
    let indirect = "def invoke[F: def() -> None](callback: F):\n    callback()\n\ndef main():\n    var xs: List[Int] = [1, 2]\n    def grow() {mut xs}:\n        xs.append(3)\n    var view = Span(xs)\n    invoke(grow)\n    print(view[0])\n";
    let error = own_linked(indirect).unwrap_err();
    assert!(
        matches!(&error, OwnershipError::InvalidatedInteriorReference { reference, .. } if reference == "view"),
        "{error:?}"
    );
}

#[test]
fn callable_capture_effects_end_at_the_call_boundary() {
    let source = "def main():\n    var value = 1\n    def replace() {mut value}:\n        value = 2\n    ref alias = value\n    print(alias)\n    replace()\n    print(value)\n";
    assert!(own(source).is_ok());
}

#[test]
fn returned_reference_binding_permits_owner_writes() {
    // The `ref` binding of a returned reference names its origin without
    // excluding writes to the owner, before or after its last use; the pin
    // runs both.
    let source = "def borrow(ref value: Int) -> ref[value] Int:\n    return value\n\ndef main():\n    var value = 1\n    ref alias = borrow(value)\n    value = 2\n    print(alias)\n";
    assert!(own(source).is_ok());

    let after_last_use = "def borrow(ref value: Int) -> ref[value] Int:\n    return value\n\ndef main():\n    var value = 1\n    ref alias = borrow(value)\n    print(alias)\n    value = 2\n    print(value)\n";
    assert!(own(after_last_use).is_ok());
}

#[test]
fn use_after_move_is_rejected() {
    let src = format!(
        "{THING}def main():\n    var a: Thing = Thing(1)\n    var b: Thing = a^\n    print(a.x)\n"
    );
    match own(&src) {
        Err(OwnershipError::UseAfterMove { var, span }) => {
            assert_eq!(var, "a");
            // The message names the moved variable `a`; the span points at the
            // offending use expression `a.x` in `print(a.x)`.
            assert_eq!(&src[span.span.0..span.span.1], "a.x");
        }
        other => panic!("expected UseAfterMove, got {other:?}"),
    }
}

#[test]
fn double_transfer_is_use_after_move() {
    let src = format!(
        "{THING}def main():\n    var a: Thing = Thing(1)\n    var b: Thing = a^\n    var c: Thing = a^\n    print(b.x)\n"
    );
    assert!(matches!(
        own(&src),
        Err(OwnershipError::UseAfterMove { .. })
    ));
}

#[test]
fn conditional_move_is_rejected() {
    // Moved on one branch of an `if`, then used after the merge.
    let src = format!(
        "{THING}def main():\n    var flag: Bool = True\n    var a: Thing = Thing(1)\n    if flag:\n        var b: Thing = a^\n    print(a.x)\n"
    );
    match own(&src) {
        Err(OwnershipError::ConditionallyMoved { var, .. }) => assert_eq!(var, "a"),
        other => panic!("expected ConditionallyMoved, got {other:?}"),
    }
}

#[test]
fn move_in_loop_is_rejected() {
    // The first iteration moves `a`; the back-edge makes it (maybe-)moved on entry
    // to the second, so the transfer is flagged.
    let src = format!(
        "{THING}def main():\n    var a: Thing = Thing(1)\n    for i in range(3):\n        var b: Thing = a^\n        print(b.x)\n"
    );
    assert!(own(&src).is_err());
}

#[test]
fn use_after_move_through_a_place_write() {
    // Writing a field of a moved value is a use-after-move (caught via the place
    // root, not just a plain read).
    let src = format!(
        "{THING}def main():\n    var a: Thing = Thing(1)\n    var b: Thing = a^\n    a.x = 5\n"
    );
    assert!(matches!(
        own(&src),
        Err(OwnershipError::UseAfterMove { .. })
    ));
}

// Two non-copyable struct fields, so a partial move of one is unambiguous.
const PAIR: &str = "@fieldwise_init\nstruct Inner:\n    var id: Int\n\n@fieldwise_init\nstruct Pair:\n    var a: Inner\n    var b: Inner\n\n";

#[test]
fn partial_move_then_sibling_use_is_rejected() {
    // Moving `p.a` out and reading `p.b` before writing `p.a` back leaves `p`
    // with a hole it cannot be destroyed through, as upstream.
    let src = format!(
        "{PAIR}def main():\n    var p: Pair = Pair(Inner(1), Inner(2))\n    var x: Inner = p.a^\n    print(x.id)\n    print(p.b.id)\n"
    );
    match own(&src) {
        Err(OwnershipError::ConsumedFieldUsedLater { field, var, .. }) => {
            assert_eq!(field, "p.a");
            assert_eq!(var, "p");
        }
        other => panic!("expected ConsumedFieldUsedLater of p.a, got {other:?}"),
    }
}

#[test]
fn use_of_moved_field_is_rejected() {
    // Reading the moved-out field itself is a use-after-move, named at the field.
    let src = format!(
        "{PAIR}def main():\n    var p: Pair = Pair(Inner(1), Inner(2))\n    var x: Inner = p.a^\n    print(p.a.id)\n"
    );
    match own(&src) {
        Err(OwnershipError::UseAfterMove { var, .. }) => assert_eq!(var, "p.a"),
        other => panic!("expected UseAfterMove of p.a, got {other:?}"),
    }
}

#[test]
fn whole_use_after_partial_move_is_rejected() {
    // Using the whole `p` (here transferring it) after a field was moved out is a
    // use-after-move, blamed on the moved field.
    let src = format!(
        "{PAIR}def main():\n    var p: Pair = Pair(Inner(1), Inner(2))\n    var x: Inner = p.a^\n    var q: Pair = p^\n    print(q.b.id)\n"
    );
    match own(&src) {
        Err(OwnershipError::UseAfterMove { var, .. }) => assert_eq!(var, "p.a"),
        other => panic!("expected UseAfterMove blamed on p.a, got {other:?}"),
    }
}

#[test]
fn reinitializing_a_moved_field_is_ok() {
    // Assigning the moved field re-initializes it; the whole value is usable again.
    let src = format!(
        "{PAIR}def main():\n    var p: Pair = Pair(Inner(1), Inner(2))\n    var x: Inner = p.a^\n    p.a = Inner(9)\n    print(p.a.id)\n    var q: Pair = p^\n    print(q.a.id)\n"
    );
    assert!(
        own(&src).is_ok(),
        "reinit after partial move: {:?}",
        own(&src)
    );
}

#[test]
fn conditional_partial_move_is_rejected() {
    // Moving `p.a` on one `if` arm makes it maybe-moved after the merge.
    let src = format!(
        "{PAIR}def main():\n    var flag: Bool = True\n    var p: Pair = Pair(Inner(1), Inner(2))\n    if flag:\n        var x: Inner = p.a^\n    print(p.a.id)\n"
    );
    match own(&src) {
        Err(OwnershipError::ConditionallyMoved { var, .. }) => assert_eq!(var, "p.a"),
        other => panic!("expected ConditionallyMoved of p.a, got {other:?}"),
    }
}

#[test]
fn moving_a_field_twice_is_use_after_move() {
    let src = format!(
        "{PAIR}def main():\n    var p: Pair = Pair(Inner(1), Inner(2))\n    var x: Inner = p.a^\n    var y: Inner = p.a^\n    print(x.id)\n    print(y.id)\n"
    );
    assert!(matches!(
        own(&src),
        Err(OwnershipError::UseAfterMove { .. })
    ));
}

#[test]
fn partial_move_hole_at_exit_is_rejected() {
    let src = format!(
        "{PAIR}def main():\n    var p = Pair(Inner(1), Inner(2))\n    var x = p.a^\n    print(x.id)\n"
    );
    match own(&src) {
        Err(OwnershipError::FieldDestroyedOutOfTheMiddle { field, .. }) => {
            assert_eq!(field, "p.a");
        }
        other => panic!("expected FieldDestroyedOutOfTheMiddle of p.a, got {other:?}"),
    }
}

#[test]
fn partial_move_then_whole_redefinition_is_rejected() {
    let src = format!(
        "{PAIR}def main():\n    var p = Pair(Inner(1), Inner(2))\n    var x = p.a^\n    print(x.id)\n    p = Pair(Inner(3), Inner(4))\n    print(p.a.id)\n"
    );
    match own(&src) {
        Err(OwnershipError::FieldDestroyedOutOfTheMiddle { field, .. }) => {
            assert_eq!(field, "p.a");
        }
        other => panic!("expected FieldDestroyedOutOfTheMiddle of p.a, got {other:?}"),
    }
}

#[test]
fn partial_move_sibling_write_is_rejected() {
    let src = format!(
        "{PAIR}def main():\n    var p = Pair(Inner(1), Inner(2))\n    var x = p.a^\n    p.b = Inner(3)\n"
    );
    assert!(
        matches!(
            own(&src),
            Err(OwnershipError::ConsumedFieldUsedLater { .. })
        ),
        "{:?}",
        own(&src)
    );
}

#[test]
fn deinit_receiver_direct_field_move_leaves_siblings_usable() {
    // A `deinit` receiver's direct fields are independent values: moving one
    // out leaves no hole in the receiver.
    let src = format!(
        "{PAIR}struct Outer:\n    var a: Inner\n    var b: Inner\n    def __init__(out self):\n        self.a = Inner(1)\n        self.b = Inner(2)\n    def take_b(deinit self) -> Inner:\n        var b = self.b^\n        print(self.a.id)\n        return b^\n\ndef main():\n    var o = Outer()\n    var b = o^.take_b()\n    print(b.id)\n"
    );
    assert!(own(&src).is_ok(), "{:?}", own(&src));
}

#[test]
fn deinit_receiver_nested_field_move_is_rejected() {
    // A move below a direct field is an ordinary hole in that field's value.
    let src = format!(
        "{PAIR}struct Outer:\n    var p: Pair\n    def __init__(out self, var p: Pair):\n        self.p = p^\n    def __deinit__(deinit self):\n        var x = self.p.a^\n        print(\"deinit\", x.id, self.p.b.id)\n\ndef main():\n    var o = Outer(Pair(Inner(1), Inner(2)))\n"
    );
    match own(&src) {
        Err(OwnershipError::ConsumedFieldUsedLater { field, var, .. }) => {
            assert_eq!(field, "self.p.a");
            assert_eq!(var, "self");
        }
        other => panic!("expected ConsumedFieldUsedLater of self.p.a, got {other:?}"),
    }
}

#[test]
fn mut_parameter_reinit_after_partial_move_is_ok() {
    let src = format!(
        "{PAIR}def fix(mut p: Pair):\n    var x = p.a^\n    print(x.id)\n    p.a = Inner(7)\n\ndef main():\n    var p = Pair(Inner(1), Inner(2))\n    fix(p)\n    print(p.a.id, p.b.id)\n"
    );
    assert!(own(&src).is_ok(), "{:?}", own(&src));
}

#[test]
fn mut_parameter_transferred_away_must_be_written_back() {
    // A `mut` parameter is the caller's storage: whole or in part, it holds
    // a value again on every path that leaves the function.
    let whole = format!(
        "{PAIR}def take(mut p: Pair) -> Pair:\n    return p^\n\ndef main():\n    var p = Pair(Inner(1), Inner(2))\n    var q = take(p)\n    print(q.a.id)\n"
    );
    match own(&whole) {
        Err(OwnershipError::ReferenceParameterLeftUninitialized { var, .. }) => {
            assert_eq!(var, "p");
        }
        other => panic!("expected ReferenceParameterLeftUninitialized of p, got {other:?}"),
    }
    let field = format!(
        "{PAIR}def take(mut p: Pair) -> Inner:\n    return p.a^\n\ndef main():\n    var p = Pair(Inner(1), Inner(2))\n    print(take(p).id)\n"
    );
    match own(&field) {
        Err(OwnershipError::ReferenceParameterLeftUninitialized { var, .. }) => {
            assert_eq!(var, "p.a");
        }
        other => panic!("expected ReferenceParameterLeftUninitialized of p.a, got {other:?}"),
    }
    let refilled = format!(
        "{PAIR}def take(mut p: Pair, c: Bool) -> Pair:\n    var q = Pair(Inner(5), Inner(6))\n    if c:\n        q = p^\n        p = Pair(Inner(3), Inner(4))\n    return q^\n\ndef main():\n    var p = Pair(Inner(1), Inner(2))\n    var q = take(p, True)\n    print(q.a.id, p.a.id)\n"
    );
    assert!(own(&refilled).is_ok(), "{:?}", own(&refilled));
    let read_between = format!(
        "{PAIR}def take(mut p: Pair) -> Pair:\n    var q = p^\n    print(p.a.id)\n    p = Pair(Inner(3), Inner(4))\n    return q^\n\ndef main():\n    var p = Pair(Inner(1), Inner(2))\n    var q = take(p)\n    print(q.a.id)\n"
    );
    assert!(
        matches!(own(&read_between), Err(OwnershipError::UseAfterMove { .. })),
        "{:?}",
        own(&read_between)
    );
}

#[test]
fn use_after_move_through_a_method_call() {
    let src = "@fieldwise_init\nstruct Thing:\n    var x: Int\n    def get(self) -> Int:\n        return self.x\n\ndef main():\n    var a: Thing = Thing(1)\n    var b: Thing = a^\n    print(a.get())\n";
    assert!(matches!(own(src), Err(OwnershipError::UseAfterMove { .. })));
}

#[test]
fn mutable_element_loop_runs_beside_a_live_whole_place_view() {
    // A `for ref` loop's element writes run beside a live whole-place view
    // of the list (a `Span`, at the list's own origin), as the pin runs
    // them. A `ref` binding of a shared reference returned by an
    // immutable-origin def names an origin and excludes nothing, as at the
    // pin. A value loop reads only and coexists with the view; iterating the
    // view itself writes through to the list; and an interior read inside
    // the `for ref` loop keeps its generation semantics.
    let element_writes = "def main():\n    var xs: List[Int] = [1, 2]\n    var view = Span(xs)\n    for ref x in xs:\n        x += 1\n    print(view[0])\n";
    assert!(
        own_linked(element_writes).is_ok(),
        "{:?}",
        own_linked(element_writes)
    );
    let borrowed_view = "def borrow[origin: Origin[mut=False]](ref[origin] values: List[Int]) -> ref[origin] List[Int]:\n    return values\n\ndef main():\n    var values: List[Int] = [1, 2, 3]\n    ref view = borrow(values)\n    for ref x in values:\n        x += 1\n    print(view[0])\n";
    assert!(own_linked(borrowed_view).is_ok());
    let accepted = "def main():\n    var xs: List[Int] = [1, 2]\n    var view = Span(xs)\n    var total = 0\n    for x in xs:\n        total += x\n    print(total, view[0])\n    for ref y in view:\n        y += 10\n    print(xs[0], xs[1])\n    for ref z in xs:\n        print(len(xs), z)\n    for ref a in xs:\n        for ref b in xs:\n            b += 1\n        a += 1\n    print(xs[0], xs[1])\n";
    assert!(own_linked(accepted).is_ok());
}

#[test]
fn immutable_ref_arguments_are_shared_reads_at_the_call() {
    // A place lent to a `ref` parameter under an immutable origin contract
    // (`Origin[mut=False]`) is a shared read at the call, so two such views
    // of one place coexist — a single-`__init__` construction (called by its
    // bare struct name) and a free def alike. A view's loan excludes
    // nothing, so a write to the source while the view lives and two
    // mutable-origin views run too, as the pin runs them.
    let view = "struct View[o: Origin[mut=False]](Copyable, Movable):\n    var _v: Pointer[Int, Self.o]\n    def __init__(out self, ref[Self.o] value: Int):\n        self._v = Pointer(to=value)\n    def get(self) -> Int:\n        return self._v[]\n\ndef borrow[o: Origin[mut=False]](ref[o] value: Int) -> ref[o] Int:\n    return value\n\ndef peek[o: Origin[mut=False]](ref[o] value: Int) -> Int:\n    return value\n\n";
    let accepted = format!(
        "{view}def main():\n    var w = 1\n    var a = View(w)\n    var b = View(w)\n    print(a.get(), b.get())\n    ref alias = borrow(w)\n    print(peek(w))\n    print(alias)\n"
    );
    assert!(own_linked(&accepted).is_ok());
    let source_write = format!(
        "{view}def main():\n    var w = 1\n    var a = View(w)\n    w += 1\n    print(a.get())\n"
    );
    assert!(
        own_linked(&source_write).is_ok(),
        "{:?}",
        own_linked(&source_write)
    );
    let mutable_twin = "struct MutView[o: Origin[mut=True]](Copyable, Movable):\n    var _v: Pointer[Int, Self.o]\n    def __init__(out self, ref[Self.o] value: Int):\n        self._v = Pointer(to=value)\n    def get(self) -> Int:\n        return self._v[]\n\ndef main():\n    var w = 1\n    var a = MutView(w)\n    var b = MutView(w)\n    print(a.get(), b.get())\n";
    assert!(
        own_linked(mutable_twin).is_ok(),
        "{:?}",
        own_linked(mutable_twin)
    );
    // Upstream's `Named[T, o: ImmOrigin]`: two over one value, bound or
    // temporary, print `a=5 b=5`.
    let named = "from std.format._utils import Named\n\ndef main():\n    var w = 5\n    var a = Named(\"a\", w)\n    var b = Named(\"b\", w)\n    print(a, b)\n    print(Named(\"c\", w), Named(\"d\", w))\n";
    assert!(own_linked(named).is_ok());
    let named_write = "from std.format._utils import Named\n\ndef main():\n    var w = 5\n    var a = Named(\"a\", w)\n    w += 1\n    print(a)\n";
    assert!(
        own_linked(named_write).is_ok(),
        "{:?}",
        own_linked(named_write)
    );
}

/// The value `source` abandons and why.
fn abandoned(source: &str) -> (String, String) {
    match own_linked(source) {
        Err(OwnershipError::Abandoned {
            var: Some(var),
            message,
            ..
        }) => (var, message),
        other => panic!("expected an abandoned value, got {other:?}"),
    }
}

#[test]
fn a_linear_parameter_is_abandoned_where_a_deinit_one_is_not() {
    let program = |convention| {
        format!(
            "@explicit_destroy(\"use eat\")\nstruct W(Movable, Deinitable where False):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def eat(deinit self, {convention} other: W):\n        pass\n\ndef main():\n    var w = W(1)\n    w^.eat(W(2))\n"
        )
    };
    assert!(own_linked(&program("deinit")).is_ok());
    let (var, message) = abandoned(&program("var"));
    assert_eq!((var.as_str(), message.as_str()), ("other", "use eat"));
}

#[test]
fn a_struct_that_denies_its_destructor_is_abandoned_without_the_decorator() {
    let (var, message) = abandoned(
        "struct Linear(Deinitable where False):\n    def __init__(out self):\n        pass\n    def close(deinit self):\n        pass\n\ndef main():\n    var value = Linear()\n",
    );
    assert_eq!(var, "value");
    assert_eq!(
        message,
        "type 'Linear' does not conform to 'Deinitable' and must be explicitly destroyed"
    );
}

#[test]
fn a_conditional_destructor_is_proven_by_the_enclosing_clauses() {
    let conditional = "@explicit_destroy(\"close Box\")\nstruct Box[T: Movable](\n    Movable, Deinitable where conforms_to(T, Deinitable)\n):\n    var value: Self.T\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n\n";
    assert!(
        own_linked(&format!(
            "{conditional}def consume[T: Movable](var incoming: Box[T]) where conforms_to(T, Deinitable):\n    var local = incoming^\n\nstruct Owner[T: Movable]:\n    def consume(self, var incoming: Box[Self.T]) where conforms_to(Self.T, Deinitable):\n        var local = incoming^\n\ndef main():\n    pass\n"
        ))
        .is_ok()
    );
    let (var, message) = abandoned(&format!(
        "{conditional}def abandon[T: Movable](var incoming: Box[T]):\n    var local = incoming^\n\ndef main():\n    pass\n"
    ));
    assert_eq!((var.as_str(), message.as_str()), ("local", "close Box"));
}

#[test]
fn a_value_a_raise_leaves_behind_is_abandoned_at_the_call() {
    let linear = "@explicit_destroy(\"close L\")\nstruct L(Movable, Deinitable where False):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def close(deinit self):\n        pass\n\ndef take(var a: L, n: Int):\n    a^.close()\n\ndef boom(n: Int) raises -> Int:\n    return n\n\n";
    // The call consumes `L(1)` only after `boom` ran, so `boom`'s error
    // abandons the temporary.
    let source = format!("{linear}def main() raises:\n    take(L(1), boom(1))\n");
    let Err(error) = own_linked(&source) else {
        panic!("expected an abandoned value");
    };
    assert!(
        matches!(&error, OwnershipError::Abandoned { var: Some(var), thrown: true, .. } if var == "(expression temporary)"),
        "{error:?}"
    );
    let (start, _) = error.span();
    assert!(source[start..].starts_with("boom(1)"), "{start}");
    // An error a handler in the function catches leaves behind nothing a
    // later statement consumes.
    assert!(
        own_linked(&format!(
            "{linear}def main():\n    var l = L(1)\n    try:\n        raise Error(\"x\")\n    except e:\n        print(e)\n    l^.close()\n"
        ))
        .is_ok()
    );
}

#[test]
fn a_loop_ending_is_no_error_that_abandons_a_value() {
    let source = "@explicit_destroy(\"close L\")\nstruct L(Movable, Deinitable where False):\n    def __init__(out self):\n        pass\n    def close(deinit self):\n        pass\n\ndef main():\n    var l = L()\n    for _ in range(3):\n        print(1)\n";
    let error = own_linked(source).expect_err("expected an abandoned value");
    assert!(
        matches!(&error, OwnershipError::Abandoned { thrown: false, .. }),
        "{error:?}"
    );
}

#[test]
fn an_abandoned_value_is_reported_where_it_dies() {
    let source = "struct Linear(Deinitable where False):\n    def __init__(out self):\n        pass\n\ndef main():\n    var value = Linear()\n";
    let Err(error) = own_linked(source) else {
        panic!("expected an abandoned value");
    };
    let (start, _) = error.span();
    assert!(source[start..].starts_with("Linear()"), "{start}");
}
