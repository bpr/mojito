# Self-hosted lazy template string, an ordinary variadic struct generator.
# The checker writes a `t"…"` literal as a call of `__make_tstring`, the
# entry point it names by module path, over an interleaved pack of the
# literal segments (as `String`s) and the interpolation snapshots (typed
# values; a place that is not ImplicitlyCopyable arrives pre-formatted as a
# string).  Formatting is deferred: write_to streams the captured elements in
# source order, so print/String() consume a TString through the ordinary
# Writable machinery.

from std.range import range
from std.builtin.len import len
from std.memory.memory import forget_deinit


struct TString[*Ts: Movable & Writable](Deinitable, Movable, Writable):
    comptime __unsafe_is_trivially_deinitable = Self.Ts.all[
        IsTriviallyDeinitable
    ]()

    var storage: Tuple[*Self.Ts]

    @inline(.always)
    def __init__(out self, var *args: *Self.Ts):
        self.storage = Tuple(*args^)

    # The pin's `TString` holds references, so it is `Deinitable` whatever it
    # interpolates. This one destroys the copies whose type can be.
    def __deinit__(deinit self):
        comptime for i in range(len(Self.Ts)):
            comptime if conforms_to(Self.Ts[i], Deinitable):
                Pointer(to=self.storage[i]).unsafe_deinit_pointee()
        forget_deinit(self.storage^)

    def write_to(self, mut writer: Some[Writer]):
        comptime for i in range(len(Self.Ts)):
            # The unrolled iterations share one scope, so the ref binding
            # needs a nested block; the ref read keeps non-Copyable
            # captured values legal where a value read would demand a copy.
            if True:
                ref element = self.storage[i]
                writer.write(element)

    # The interpolated values are not shown, as upstream's
    # `FormatStruct(writer, "TString").fields()` shows none.
    def write_repr_to(self, mut writer: Some[Writer]):
        writer.write("TString()")


@inline(.always)
def __make_tstring[*Ts: Movable & Writable](
    var *args: *Ts, out tstring: TString[*Ts]
):
    """Build the `TString` a `t"…"` literal stands for."""
    tstring = TString(*args^)
