# Upstream's `std/collections/string/string_span.mojo` at its own module
# path, holding `_get_kgen_string`, `get_static_string`, and
# `_unsafe_strlen` verbatim, and
# importing the string iterators from `iterators`, as upstream's does.
# Upstream's module also declares `StringSpan` itself, which Mojito keeps
# in `std/string.mojo`, whence this module imports it.
#
# Omitted: the rest of upstream's module, which lives in `std/string.mojo`.
"""Implements the `StringSpan` type and related utilities for efficient string operations."""

from std.collections.string.iterators import (
    CodepointSliceIter,
    CodepointsIter,
    GraphemeSliceIter,
)
from std.memory.pointer import ImmPointer
from std.string import StaticString, StringSlice, StringSpan


@inline(.nodebug)
def _get_kgen_string[
    string: StaticString, *extra: StaticString
]() -> __mlir_type.`!kgen.string`:
    """Form a `!kgen.string` from compile-time StringSpan values concatenated.

    Parameters:
        string: The first string span to use.
        extra: Additional string spans to concatenate.

    Returns:
        The string value as a `!kgen.string`.
    """
    return __mlir_attr[
        `#kgen.param.expr<data_to_str,`,
        string,
        `,`,
        extra.values,
        `> : !kgen.string`,
    ]


@inline(.nodebug)
def get_static_string[
    string: StaticString, *extra: StaticString
]() -> StaticString:
    """Form a StaticString from compile-time StringSpan values. This
    guarantees that the returned string is compile-time constant in static
    memory.  It also guarantees that there is a 'nul' zero byte at the end,
    which is not included in the returned range.

    Parameters:
        string: The first StringSpan value.
        extra: Additional StringSpan values to concatenate.

    Returns:
        The string value as a StaticString.
    """
    return StaticString(_get_kgen_string[string, *extra]())


def _unsafe_strlen(ptr: ImmPointer[Byte, _], max: Int = Int.MAX) -> Int:
    """Get the length of a null-terminated string from a pointer.

    Args:
        ptr: The null-terminated pointer to the string.
        max: The maximum size of the string.

    Returns:
        The length of the null terminated string without the null terminator.

    Notes:
        The length does NOT include the null terminator.
    """
    var offset = 0
    while offset < max and ptr[unsafe_offset=offset]:
        offset += 1
    return offset
