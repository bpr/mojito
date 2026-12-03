# Upstream's `std/builtin/_format_float.mojo`, in part: `_write_float`, the
# writer `SIMD.write_to` calls for a floating-point lane. Upstream's body is
# Dragonbox over `UInt128` tables; until R159 ports it, this body is a
# staged leaf that writes the shortest round-trip text of the value widened
# to `Float64`, which the runtime's `mjrt_fmt_f64` puts in a byte buffer.
# The leaf and its callee go with R159.
"""Implements the float writer `SIMD.write_to` calls."""

from std.collections import Array
from std.ffi import external_call
from std.span import Span
from std.string import StringSlice


def _write_float[
    W: Writer, dtype: DType, //
](mut writer: W, value: Scalar[dtype]) where dtype.is_floating_point():
    """Write a SIMD float type into a Writer.

    Parameters:
        W: The type of the Writer.
        dtype: The type of the float being passed in.

    Args:
        writer: The Writer to write the float to.
        value: The float to write into the Writer.
    """
    var digits = Array[Byte, 32](uninitialized=True)
    var length = external_call["mjrt_fmt_f64", Int](
        value.cast[DType.float64](), digits.unsafe_ptr()
    )
    writer.write_string(
        StringSlice(
            unsafe_from_utf8=Span(unsafe_ptr=digits.unsafe_ptr(), length=length)
        )
    )
