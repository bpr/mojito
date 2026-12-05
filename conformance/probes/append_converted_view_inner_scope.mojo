# PROBE: a method call on an outer list taking `String(span)`, where the
# span borrows a local of an inner scope.
#
# The pin prints `1`. Mojito fails MIR verification ("drop.var of slot $v1
# ('entry') that some path reaching it does not hold"): drop elaboration
# keeps `entry` live past the `if`, as though `names` held its loan, and
# drops it on entry to the `then` arm. Binding `var s = String(name_str)`
# and appending `s^` runs. Upstream's `_DirHandle._list_linux`
# (`std/os/os.mojo`) has this shape (R2849).
#
# Observed 2026-12-04 against `Mojo 1.3.0.dev2026111316 (82498b3d)`.
#
# Run:    mojo run append_converted_view_inner_scope.mojo
#         cargo run -- run conformance/probes/append_converted_view_inner_scope.mojo
def main():
    var names = List[String]()
    if True:
        var entry = List[UInt8]()
        entry.append(65)
        entry.append(65)
        var name_str = StringSpan(unsafe_from_utf8=Span(entry))
        names.append(String(name_str))
    print(len(names))
