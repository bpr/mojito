# An `@inline(.always)` initializer taking `ref[Self.o]`, applied at an
# explicit `AnyOrigin`, splices its pointer field from the argument.
from std.format._utils import Named


struct Held[T: Writable, o: Origin[mut=True]](Writable):
    var _value: Pointer[Self.T, Self.o]

    @inline(.always)
    def __init__(out self, ref[Self.o] value: Self.T):
        self._value = Pointer(to=value)

    @inline(.always)
    def write_to(self, mut writer: Some[Writer]):
        writer.write("held=", self._value[])


def main():
    var x = 5
    var n = Named[Int, ImmAnyOrigin]("k", x)
    print(n)
    var y = 7
    var h = Held[Int, MutAnyOrigin](y)
    print(h)
    var z = 9
    var g = Held[Int, origin_of(z)](z)
    print(g)
