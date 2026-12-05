# PROBE: a struct construction infers its `mut` binder from the origin of a
# `ref` bound to a temporary's field.
#
# The pin prints `2 True`, and so does Mojito: the construction binds
# `V.mut` from the `Span[True, ...]` argument's `mut` slot, as upstream
# unifies the two applications, rather than from the temporary's owner.
# Upstream's `_DirHandle._list_linux` (`std/os/os.mojo`) has this shape
# (R2848).
#
# Observed 2026-12-04 against `Mojo 1.3.0.dev2026111316 (82498b3d)`.
#
# Run:    mojo run ref_temporary_field_struct_mut_binder.mojo
#         cargo run -- run conformance/probes/ref_temporary_field_struct_mut_binder.mojo
from std.collections import Array


struct D(Copyable):
    var t: Int8
    var name: Array[Int8, 4]

    def __init__(out self):
        self.t = 1
        self.name = Array[Int8, 4](fill=65)


def make() -> D:
    return D()


struct V[mut: Bool, //, origin: Origin[mut=mut]]:
    var n: Int

    def __init__(out self, *, s: Span[Byte, Self.origin]):
        self.n = len(s)


def main():
    ref name = make().name
    var p = name.unsafe_ptr().unsafe_bitcast[Byte]()
    var v = V(s=Span(unsafe_ptr=p, length=2))
    print(v.n, v.mut)
