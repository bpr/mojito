# Mojito's subset of upstream `std/format/_utils.mojo`: the repr vocabulary
# `write_repr_to` bodies build on. `TypeNames` writes a type pack's
# unqualified names, `FormatStruct` writes `Name[params](fields)` through
# upstream's fluent chain (`FormatStruct(writer, "Name").params(...)
# .fields(...)`), `Named` writes `name=value`, and `Repr` writes a value's
# `write_repr_to`. Not ported: the free `write_to`/`write_repr_to`. The
# bundled collections' `write_repr_to` bodies write their text directly
# through `_unqualified_type_name` rather than the builder, so an instance
# mints no builder or `TypeNames` specialization of its own.
# `_FlushingWriteBuffer` is the buffer the library `print` writes through.

from std.collections.array import Array
from std.reflection.type_info import _unqualified_type_name
from std.span import Span
from std.string import String, StringSlice
from std.range import range

comptime FLUSHING_WRITE_BUFFER_BYTES = 4096


# The comma-separated unqualified names of a type pack: `TypeNames[Int,
# String]()` writes `SIMD[DType.int, 1], String`. Upstream's body writes
# each element through a `{}`-capturing nested `def` and
# `write_sequence_to`, which waits on R813; this one writes the same
# elements with a `comptime for`.
struct TypeNames[*Ts: AnyType](ImplicitlyCopyable, Writable):
    """A wrapper type that writes a comma-separated list of type names."""

    var _unused: Int

    def __init__(out self):
        self._unused = 0

    @inline(.always)
    def write_to(self, mut writer: Some[Writer]):
        comptime for i in range(Self.Ts.length):
            if i > 0:
                writer.write(", ")
            writer.write(_unqualified_type_name[Self.Ts[i]]())


# Upstream's builder for `Name[param, ...](field, ...)` representations. The
# constructor writes the name; `params` writes the bracketed parameter list
# and returns the builder for chaining; `fields` writes the parenthesized
# field list, either from its arguments, each written through
# `Writer.write`, or through a callback that writes the list's content.
struct FormatStruct[T: Writer, o: Origin[mut=True]](Movable):
    var _writer: Pointer[Self.T, Self.o]

    @inline(.always)
    def __init__(out self, ref[Self.o] writer: Self.T, var name: String):
        writer.write(name)
        self._writer = Pointer(to=writer)

    @inline(.always)
    def params[*Ts: Writable](self, *args: *Ts) -> ref[self] Self:
        self._writer[].write("[")
        comptime for i in range(Ts.length):
            if i > 0:
                self._writer[].write(", ")
            self._writer[].write(args[i])
        self._writer[].write("]")
        return self

    @inline(.always)
    def fields[*Ts: Writable](self, *args: *Ts):
        self._writer[].write("(")
        comptime for i in range(Ts.length):
            if i > 0:
                self._writer[].write(", ")
            self._writer[].write(args[i])
        self._writer[].write(")")

    @inline(.always)
    def fields(self, fields_fn: Some[def[T: Writer](mut T)]):
        self._writer[].write_string("(")
        fields_fn(self._writer[])
        self._writer[].write_string(")")


# Upstream's wrapper writing the referenced value's `write_repr_to`, so a
# builder that calls `write_to` on each element writes its representation.
struct Repr[T: Writable, o: ImmOrigin](ImplicitlyCopyable, Writable):
    var _value: Pointer[Self.T, Self.o]

    @inline(.always)
    def __init__(out self, ref[Self.o] value: Self.T):
        self._value = Pointer(to=value)

    @inline(.always)
    def write_to(self, mut writer: Some[Writer]):
        self._value[].write_repr_to(writer)


# Upstream's `name=value` wrapper: a reference to the value, not a copy.
struct Named[T: Writable, o: Origin[mut=False]](ImplicitlyCopyable, Writable):
    var _name: String
    var _value: Pointer[Self.T, Self.o]

    @inline(.always)
    def __init__(out self, var name: String, ref[Self.o] value: Self.T):
        self._name = name^
        self._value = Pointer(to=value)

    @inline(.always)
    def write_to(self, mut writer: Some[Writer]):
        writer.write(self._name, "=", self._value[])


struct _FlushingWriteBuffer[
    origin: MutOrigin,
    W: Writer,
    //,
    capacity_bytes: Int = FLUSHING_WRITE_BUFFER_BYTES,
](Writer):
    """Batches small writes to a downstream writer, flushing when it fills up.

    This handles output of any size, but the bytes leave in chunks, so callers
    that need the whole message contiguous want `_FixedWriteBuffer` instead.
    `flush()` is not automatic; the last write must be followed by one or the
    tail of the output is dropped.
    """

    var data: Array[UInt8, Self.capacity_bytes]
    var pos: Int
    var writer: Pointer[Self.W, Self.origin]

    def __init__(out self, ref[Self.origin] writer: Self.W):
        self.data = {uninitialized = True}
        self.pos = 0
        self.writer = Pointer(to=writer)

    def flush(mut self):
        self.writer[].write_string(
            StringSlice(
                unsafe_from_utf8=Span(
                    unsafe_ptr=self.data.unsafe_ptr(), length=self.pos
                )
            )
        )
        self.pos = 0

    def write_string(mut self, string: StringSlice):
        var len_bytes = string.byte_length()
        # If span is too large to fit in buffer, write directly and return
        if len_bytes > Int(Self.capacity_bytes):
            self.flush()
            self.writer[].write_string(string)
            return
        # If buffer would overflow, flush writer and reset pos to 0.
        elif self.pos + len_bytes > Self.capacity_bytes:
            self.flush()
        # Continue writing to buffer. Upstream's `unsafe_memcpy`, which
        # `std.memory` does not port, is the C `memcpy` `String` copies with.
        var copied = external_call["memcpy", Pointer[UInt8, MutUntrackedOrigin]](
            self.data.unsafe_ptr().unsafe_offset(self.pos),
            string.as_bytes().unsafe_ptr(),
            UInt(len_bytes),
        )
        self.pos += len_bytes
