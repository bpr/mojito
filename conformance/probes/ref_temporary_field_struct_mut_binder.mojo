# PROBE: a struct construction infers its `mut` binder from the origin of a
# `ref` bound to a temporary's field.
#
# The pin prints `2 True`. Mojito infers `mut = False` for `V` while the
# `Span` argument it builds from is `Span[True, ...]`, and MIR verification
# fails ("binding of Span[true, UInt8] to a slot of type Span[false,
# UInt8]"). Upstream's `_DirHandle._list_linux` (`std/os/os.mojo`) has this
# shape (R2848).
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
