# A `ref`-level rebind between two instances of a struct that differ in
# their `mut` argument, as upstream's implicit immutable `StringSpan` view
# spells it. The rebind is of the `!lit.ref` that `LowerLIT` lowers to a
# `!kgen.pointer`, so origins and their `mut=` erase and the instance
# judges the two referents alike.
@__unsafe_nested_origins_read_none
@inline(.nodebug)
def rebind_ref[
    SrcType: AnyType, //, DestType: AnyType
](ref src: SrcType) -> ref[src] DestType:
    var lit = __get_mvalue_as_litref(src)
    var rebound = rebind[Pointer[DestType, origin_of(src)]._mlir_lit_ref](lit)
    return __get_litref_as_mvalue(rebound)


struct View[mut: Bool, //, origin: Origin[mut=mut]](ImplicitlyCopyable):
    var p: Pointer[Int, Self.origin]

    def __init__(out self, ref[Self.origin] x: Int):
        self.p = Pointer(to=x)

    @inline(.always)
    @implicit
    def __init__[
        other_mut: Bool, //, other_origin: Origin[mut=other_mut]
    ](other: View[other_origin], out self: View[ImmOrigin(other_origin)]):
        self = rebind_ref[View[ImmOrigin(other_origin)]](other)

    def get(self) -> Int:
        return self.p[]


def main():
    var x = 7
    var v = View(x)
    var w: View[ImmOrigin(origin_of(x))] = v
    print(w.get())
    x = 9
    print(v.get(), w.get())
