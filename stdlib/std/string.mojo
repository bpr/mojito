# A self-hosted UTF-8 String in upstream's declared form and its three
# representations: inline (up to `_inline_capacity` bytes held in the three
# words themselves, the length in the capacity word's top byte beside
# `_flag_is_inline`), static (`_ptr_or_data` points at a literal's
# `_len_or_data` bytes, never freed or written), or a heap buffer the String
# owns, whose capacity `_capacity_or_data` carries beside
# `_flag_is_ref_counted`. An owned buffer starts with an `Atomic[Int]`
# reference count `_ref_count_size` bytes before the data, and a copy shares
# the buffer. Every mutation goes through `unsafe_ptr_mut`, which inlines a
# short static string and copies a longer or shared one out first.  Slicing and the result APIs (`find`/`rfind`/
# `startswith`/`endswith`/`split`) work in byte offsets, like `byte_length`.
#
# `s[codepoint=i]` yields a `Codepoint` value carrying both the decoded
# scalar and the character's text.  `s[grapheme=i]` and `count_graphemes()`
# segment extended grapheme clusters with a documented UAX #29 subset: a
# hand-maintained essentials classifier plus arithmetic Hangul, with GB11
# simplified to "never break after ZWJ" and GB9b (Prepend) omitted.

from std.builtin.rebind import rebind
from std.memory.alloc import alloc, dealloc, Layout, ThinAllocation
from std.atomic import Atomic, Ordering, fence
from std._plugin import CurrentPlugin
from std.os import abort

from std.collections.list import List
from std.collections.optional import Optional
from std.builtin.builtin_slice import ContiguousSlice
from std.span import Span
from std.memory.pointer import ImmPointer

from std.builtin.floatable import FloatableRaising
from std.builtin.int import IntableRaising
from std.iter import Iterator, StopIteration
from std.collections.string.iterators import (
    CodepointSliceIter,
    CodepointsIter,
    GraphemeSliceIter,
)
from std.range import range
from std.hash.hasher import Hasher
from std._string_tables import _lower_table, _lower2_table, _pow5_table, _upper_table, _upper2_table, _upper3_table
from std.builtin.len import len
from std.builtin.debug_assert import _assert_enabled

# Shared strict contiguous-slice bounds checking with the audited head's
# abort messages (upstream std/collections/check_bounds.mojo): start
# out-of-bounds, end out-of-bounds, and reversed bounds each abort with the
# index and the valid range interpolated. Lives here (not in a collections
# module) so the collection modules and String share it without an import
# cycle through the prelude's String binding.
struct _BoundsMessage(Movable, Writer):
    var text: String

    def __init__(out self):
        self.text = String("")

    def write_string(mut self, string: StringSpan):
        self.text.write_string(string)


# Upstream's element bounds check: an index outside `0..length` aborts with
# the index and the last valid index interpolated. It is on by default for
# CPU; with `cpu_default=False` it runs only under `-D ASSERT=all`.
@inline(.always)
def check_bounds[cpu_default: Bool = True](idx: Int, *, length: Int):
    if UInt(idx) < UInt(length):
        return
    comptime if cpu_default:
        comptime if _assert_enabled["safe", cpu_only=False]():
            _bounds_abort(idx, length)
    elif _assert_enabled["none", cpu_only=False]():
        _bounds_abort(idx, length)


# The failure path stays out of line so each inlined check is one compare
# and one call.
@inline(.never)
def _bounds_abort(idx: Int, size: Int):
    var message = _BoundsMessage()
    message.write(
        "index ", idx, " is out of bounds, valid range is 0 to ", size - 1
    )
    abort(message.text)


@inline(.always)
def check_slice_bounds(start: Int, end: Int, length: Int):
    if start < 0 or start > length:
        var message = _BoundsMessage()
        message.write(
            "slice start index ", start, " is out of bounds, valid range is 0 to ", length
        )
        abort(message.text)
    if end < 0 or end > length:
        var message = _BoundsMessage()
        message.write(
            "slice end index ", end, " is out of bounds, valid range is 0 to ", length
        )
        abort(message.text)
    if start > end:
        var message = _BoundsMessage()
        message.write(
            "slice start index ", start, " is greater than slice end index ", end
        )
        abort(message.text)


# Fixed-width hex-record tables (`std._string_tables`, generated from the
# pinned upstream lookups): a table is a string literal of `width`-byte
# records whose first six hex digits are an ascending codepoint key, so a
# lookup is a binary search over the literal's bytes with no compile-time
# array constant behind it.
def _hex_at(table: StringSpan, at: Int, width: Int) -> Int:
    var value = 0
    var i = 0
    while i < width:
        var b = Int(table._data[at + i])
        value = value * 16 + (b - 48 if b <= 57 else b - 87)
        i += 1
    return value


def _hex_u64_at(table: StringSpan, at: Int) -> UInt64:
    var value = UInt64(0)
    var i = 0
    while i < 16:
        var b = Int(table._data[at + i])
        value = value * UInt64(16) + UInt64(b - 48 if b <= 57 else b - 87)
        i += 1
    return value


# The index of the record keyed by `scalar`, or -1.
def _table_find(table: StringSpan, width: Int, scalar: Int) -> Int:
    var low = 0
    var high = table.byte_length() // width
    while low < high:
        var mid = (low + high) // 2
        var key = _hex_at(table, mid * width, 6)
        if key == scalar:
            return mid
        if key < scalar:
            low = mid + 1
        else:
            high = mid
    return -1


# Unicode 16 case mapping (upstream `_unicode.mojo`): the simple tables, the
# two- and three-codepoint SpecialCasing uppercase tables (`ß` -> `SS`,
# `ﬃ` -> `FFI`, ...), and the two-codepoint lowercase table (`İ` -> `i̇`).
def _has_lower_mapping(lower: StringSpan, lower2: StringSpan, scalar: Int) -> Bool:
    return _table_find(lower, 12, scalar) >= 0 or _table_find(lower2, 18, scalar) >= 0


def _has_upper_mapping(
    upper: StringSpan, upper2: StringSpan, upper3: StringSpan, scalar: Int
) -> Bool:
    if _table_find(upper, 12, scalar) >= 0:
        return True
    if _table_find(upper2, 18, scalar) >= 0:
        return True
    return _table_find(upper3, 24, scalar) >= 0


def _append_scalar(mut out: String, scalar: Int):
    var text = Codepoint._encode_utf8(scalar)
    out._append_bytes_of(text, 0, text.byte_length())


# Append the uppercase mapping of `scalar` (the `width` bytes of `src` at
# `at`) to `out`: one to three codepoints, or the original bytes when the
# tables have no entry.
def _append_uppercased(
    mut out: String,
    upper: StringSpan,
    upper2: StringSpan,
    upper3: StringSpan,
    src: StringSpan,
    at: Int,
    width: Int,
    scalar: Int,
):
    var index = _table_find(upper, 12, scalar)
    if index >= 0:
        _append_scalar(out, _hex_at(upper, index * 12 + 6, 6))
        return
    index = _table_find(upper2, 18, scalar)
    if index >= 0:
        _append_scalar(out, _hex_at(upper2, index * 18 + 6, 6))
        _append_scalar(out, _hex_at(upper2, index * 18 + 12, 6))
        return
    index = _table_find(upper3, 24, scalar)
    if index >= 0:
        _append_scalar(out, _hex_at(upper3, index * 24 + 6, 6))
        _append_scalar(out, _hex_at(upper3, index * 24 + 12, 6))
        _append_scalar(out, _hex_at(upper3, index * 24 + 18, 6))
        return
    out._append_bytes_of(src, at, width)


def _append_lowercased(
    mut out: String,
    lower: StringSpan,
    lower2: StringSpan,
    src: StringSpan,
    at: Int,
    width: Int,
    scalar: Int,
):
    var index = _table_find(lower, 12, scalar)
    if index >= 0:
        _append_scalar(out, _hex_at(lower, index * 12 + 6, 6))
        return
    index = _table_find(lower2, 18, scalar)
    if index >= 0:
        _append_scalar(out, _hex_at(lower2, index * 18 + 6, 6))
        _append_scalar(out, _hex_at(lower2, index * 18 + 12, 6))
        return
    out._append_bytes_of(src, at, width)


def _too_large_suffix() -> String:
    return " String expresses an integer too large to store in Int."


def _str_to_base_error(base: Int, str: String) -> String:
    return "String is not convertible to integer with base " + String(base) + ": '" + str + "'"


# Integer parsing with Python's literal rules (upstream `atol`): optional
# POSIX-space padding and sign, a `0b`/`0o`/`0x` prefix when it matches the
# base (base 0 detects the base from the prefix), single `_` separators
# between digits, and an overflow check against `Int`.
def atol(str: String, base: Int = 10) raises -> Int:
    if base != 0 and (base < 2 or base > 36):
        raise Error("Base must be >= 2 and <= 36, or 0.")
    var str_len = str.byte_length()
    var start = 0
    while start < str_len and str._is_posix_space_byte(Int(str.unsafe_ptr()[start])):
        start += 1
    if start >= str_len:
        raise Error(_str_to_base_error(base, str))
    var is_negative = False
    var first = Int(str.unsafe_ptr()[start])
    if first == 43 or first == 45:
        is_negative = first == 45
        start += 1
    if start >= str_len:
        raise Error(_str_to_base_error(base, str))
    var real_base = base
    var has_prefix = False
    if base == 0:
        if start == str_len - 1:
            real_base = 10
        elif Int(str.unsafe_ptr()[start]) == 48:
            var second = Int(str.unsafe_ptr()[start + 1])
            if second == 98 or second == 66:
                real_base = 2
                start += 2
                has_prefix = True
            elif second == 111 or second == 79:
                real_base = 8
                start += 2
                has_prefix = True
            elif second == 120 or second == 88:
                real_base = 16
                start += 2
                has_prefix = True
            else:
                # Only "0", "0_0", ... are legal without a prefix.
                var was_underscore = False
                var i = start + 1
                while i < str_len:
                    var b = Int(str.unsafe_ptr()[i])
                    if b == 95:
                        if was_underscore:
                            raise Error(_str_to_base_error(base, str))
                        was_underscore = True
                    elif b != 48:
                        raise Error(_str_to_base_error(base, str))
                    else:
                        was_underscore = False
                    i += 1
                real_base = 10
        elif Int(str.unsafe_ptr()[start]) >= 49 and Int(str.unsafe_ptr()[start]) <= 57:
            real_base = 10
        else:
            raise Error(_str_to_base_error(base, str))
    elif start + 1 < str_len and Int(str.unsafe_ptr()[start]) == 48:
        var second = Int(str.unsafe_ptr()[start + 1])
        if (base == 2 and (second == 98 or second == 66)) or (
            base == 8 and (second == 111 or second == 79)
        ) or (base == 16 and (second == 120 or second == 88)):
            start += 2
            has_prefix = True
    var limit = 9223372036854775807
    var pos = start
    # A negative number accumulates negatively so that `Int.MIN` (one more
    # in magnitude than `Int.MAX`) parses without overflow.
    var result = 0
    var found_digit = False
    var trailing = str_len
    var was_underscore = not (has_prefix and (real_base == 2 or real_base == 8 or real_base == 16))
    while pos < str_len:
        var b = Int(str.unsafe_ptr()[pos])
        if b == 95:
            if was_underscore:
                raise Error(_str_to_base_error(base, str))
            was_underscore = True
            pos += 1
            continue
        was_underscore = False
        var digit = -1
        if b >= 48 and b <= 57:
            digit = b - 48
        elif b >= 97 and b <= 122:
            digit = b - 97 + 10
        elif b >= 65 and b <= 90:
            digit = b - 65 + 10
        elif str._is_posix_space_byte(b):
            trailing = pos
            break
        if digit < 0 or digit >= real_base:
            raise Error(_str_to_base_error(base, str))
        found_digit = True
        var bound = (limit - digit) // real_base
        if is_negative:
            # ceil((limit + 1 - digit) / base) without forming limit + 1.
            if (limit - digit) % real_base == real_base - 1:
                bound += 1
            if result < -bound:
                raise Error(_str_to_base_error(base, str) + _too_large_suffix())
            result = result * real_base - digit
        else:
            if result > bound:
                raise Error(_str_to_base_error(base, str) + _too_large_suffix())
            result = result * real_base + digit
        pos += 1
    if was_underscore or not found_digit:
        raise Error(_str_to_base_error(base, str))
    while trailing < str_len:
        if not str._is_posix_space_byte(Int(str.unsafe_ptr()[trailing])):
            raise Error(_str_to_base_error(base, str))
        trailing += 1
    return result


def _pow10(exponent: Int) -> Float64:
    var result = 1.0
    var i = 0
    while i < exponent:
        result = result * 10.0
        i += 1
    return result


def _float_inf() -> Float64:
    var big = 1.0e308
    return big * 10.0


def _float_nan() -> Float64:
    var inf = _float_inf()
    return inf - inf


# Floating-point parsing: upstream `atof` (`_parsing_numbers`). The text is
# stripped (POSIX space, a `+` prefix, an `f`/`F` suffix) and signed,
# checked for `nan`/`inf`/`infinity`, then scanned right to left into
# 24-digit significand and exponent buffers (upstream's `CONTAINER_SIZE`,
# so longer numbers raise) that Clinger's fast path or the Eisel-Lemire
# algorithm (arXiv 2101.11408, algorithm 1) converts with correct rounding
# over the generated 128-bit power-of-five table.
def _float_error(str: String) -> String:
    return "String is not convertible to float: '" + str + "'"


def _atof_is_nan(text: StringSpan) -> Bool:
    if text._size != 3:
        return False
    return (
        (Int(text._data[0]) | 32) == 110
        and (Int(text._data[1]) | 32) == 97
        and (Int(text._data[2]) | 32) == 110
    )


# The suffix strip has already taken the `f` of `inf` (upstream's quirk).
def _atof_is_inf(text: StringSpan) -> Bool:
    if text._size == 2:
        return (Int(text._data[0]) | 32) == 105 and (Int(text._data[1]) | 32) == 110
    if text._size != 8:
        return False
    return text.lower() == "infinity"


def _atof_zero_digits() -> List[Int]:
    var digits = List[Int]()
    var i = 0
    while i < 24:
        digits.append(0)
        i += 1
    return digits^


# The value of a 24-digit buffer (upstream `to_integer`); above `UInt64`'s
# range it raises with the digits sans leading zeros.
def _atof_to_integer(digits: List[Int]) raises -> UInt64:
    var limit = UInt64(0) - UInt64(1)
    var value = UInt64(0)
    var i = 0
    while i < 24:
        var digit = UInt64(digits[i])
        if value > (limit - digit) // UInt64(10):
            var text = String()
            var j = 0
            while j < 24 and digits[j] == 0:
                j += 1
            while j < 24:
                text.write(digits[j])
                j += 1
            raise Error("The string is too large to be converted to an integer: '" + text + "'.")
        value = value * UInt64(10) + digit
        i += 1
    return value


# Upstream `_get_w_and_q_from_float_string`: read right to left, filling
# the exponent buffer until a dot or `e` proves the digits belong to the
# significand; the dot's position becomes a negative exponent adjustment.
def _atof_scan(text: StringSpan) raises -> Tuple[UInt64, Int]:
    var size = text._size
    var first = 0 if size == 0 else Int(text._data[0])
    if not ((first >= 48 and first <= 57) or first == 46):
        raise Error(
            "The first character of '"
            + text.to_string()
            + "' should be a digit or dot to convert it to a float."
        )
    var last = Int(text._data[size - 1])
    if not ((last >= 48 and last <= 57) or last == 46):
        raise Error(
            "The last character of '"
            + text.to_string()
            + "' should be a digit or dot to convert it to a float."
        )
    var exponent = _atof_zero_digits()
    var significand = _atof_zero_digits()
    var writing_exponent = True
    var array_index = 24
    var additional_exponent = 0
    var exponent_multiplier = 1
    var dot_or_e_found = False
    var i = size - 1
    while i >= 0:
        array_index -= 1
        if array_index < 0:
            raise Error("The number is too long, it's not supported yet. '" + text.to_string() + "'")
        var b = Int(text._data[i])
        if b == 46:
            dot_or_e_found = True
            if writing_exponent:
                # The digits so far were the significand, not an exponent.
                significand = exponent.copy()
                exponent = _atof_zero_digits()
                writing_exponent = False
            additional_exponent = 24 - array_index - 1
            array_index += 1
        elif b == 45:
            exponent_multiplier = -1
        elif b == 43:
            pass
        elif b == 101 or b == 69:
            dot_or_e_found = True
            writing_exponent = False
            array_index = 24
        elif b >= 48 and b <= 57:
            if writing_exponent:
                exponent[array_index] = b - 48
            else:
                significand[array_index] = b - 48
        else:
            raise Error("Invalid character(s) in the number: '" + text.to_string() + "'")
        i -= 1
    if not dot_or_e_found:
        significand = exponent.copy()
        exponent = _atof_zero_digits()
    var q = exponent_multiplier * Int(_atof_to_integer(exponent)) - additional_exponent
    var w = _atof_to_integer(significand)
    return (w, q)


# Powers of ten and integers below 2**53 are exact, so their product or
# quotient rounds once.
def _atof_clinger(w: UInt64, q: Int) -> Float64:
    if q >= 0:
        return Float64(w) * _pow10(q)
    return Float64(w) / _pow10(-q)


def _count_leading_zeros(value: UInt64) -> Int:
    if value == UInt64(0):
        return 64
    var count = 0
    var v = value
    while (v >> UInt64(63)) == UInt64(0):
        v = v << UInt64(1)
        count += 1
    return count


# The 128-bit product of two 64-bit words as (high, low), via 32-bit limbs.
def _mul_u64_wide(a: UInt64, b: UInt64) -> Tuple[UInt64, UInt64]:
    var mask = UInt64(0xFFFFFFFF)
    var a_lo = a & mask
    var a_hi = a >> UInt64(32)
    var b_lo = b & mask
    var b_hi = b >> UInt64(32)
    var ll = a_lo * b_lo
    var lh = a_lo * b_hi
    var hl = a_hi * b_lo
    var hh = a_hi * b_hi
    var mid = (ll >> UInt64(32)) + (lh & mask) + (hl & mask)
    var low = (ll & mask) | ((mid & mask) << UInt64(32))
    var high = hh + (lh >> UInt64(32)) + (hl >> UInt64(32)) + (mid >> UInt64(32))
    return (high, low)


# Upstream `get_128_bit_truncated_product`: `w` times the 128-bit power of
# five for `q`, refined by the next word when the top 55 bits are all set.
def _atof_truncated_product(w: UInt64, q: Int) -> Tuple[UInt64, UInt64]:
    var table = _pow5_table()
    var index = 2 * (q + 342)
    var product = _mul_u64_wide(w, _hex_u64_at(table, 16 * index))
    var high = product[0]
    var low = product[1]
    var precision_mask = (UInt64(1) << UInt64(55)) - UInt64(1)
    if (high & precision_mask) == precision_mask:
        var second = _mul_u64_wide(w, _hex_u64_at(table, 16 * (index + 1)))
        low = low + second[0]
        if second[0] > low:
            high = high + UInt64(1)
    return (high, low)


# `m * 2**exponent` exactly: the result is representable by construction,
# so every power-of-two step stays exact.
def _ldexp(m: UInt64, exponent: Int) -> Float64:
    var value = Float64(m)
    var two64 = 1.0
    var i = 0
    while i < 64:
        two64 = two64 * 2.0
        i += 1
    var e = exponent
    while e >= 64:
        value = value * two64
        e -= 64
    while e <= -64:
        value = value / two64
        e += 64
    var rest = 1.0
    var steps = e if e >= 0 else -e
    i = 0
    while i < steps:
        rest = rest * 2.0
        i += 1
    if e >= 0:
        return value * rest
    return value / rest


def _atof_lemire(significand: UInt64, q: Int) -> Float64:
    var w = significand
    if w == UInt64(0):
        return 0.0
    if q < -342:
        return 0.0
    if q > 308:
        return _float_inf()
    var l = _count_leading_zeros(w)
    w = w << UInt64(l)
    var product = _atof_truncated_product(w, q)
    var high = product[0]
    var low = product[1]
    var upper_bit = Int(high >> UInt64(63))
    var m = high >> UInt64(upper_bit + 9)
    var p = (((152170 + 65536) * q) >> 16) + 63 - l + upper_bit
    if p <= (-1022 - 64):
        return 0.0
    if p < -1022:
        # Subnormal: shift the mantissa down, rounding half up.
        var shift = -1022 - p
        m = m >> UInt64(shift)
        if (m & UInt64(1)) == UInt64(1):
            m += UInt64(1)
        m = m >> UInt64(1)
        return _ldexp(m, -1074)
    # Round ties to even where the truncated product could be exactly half.
    if q >= -4 and q <= 23:
        if low <= UInt64(1):
            if (m & UInt64(3)) == UInt64(1):
                var ratio = high // m
                if ratio != UInt64(0):
                    if (ratio & (ratio - UInt64(1))) == UInt64(0):
                        m -= UInt64(2)
    if (m & UInt64(1)) == UInt64(1):
        m += UInt64(1)
    m = m >> UInt64(1)
    if m == (UInt64(1) << UInt64(53)):
        m = m >> UInt64(1)
        p += 1
    if p > 1023:
        return _float_inf()
    return _ldexp(m, p - 52)


def atof(str: String) raises -> Float64:
    if str.byte_length() == 0 or (str.byte_length() == 1 and Int(str.unsafe_ptr()[0]) == 46):
        raise Error(_float_error(str))
    var whole = StringSpan(str)
    var trimmed = whole.strip()
    var unplussed = trimmed.removeprefix("+")
    var unsuffixed = unplussed.removesuffix("f")
    var text = unsuffixed.removesuffix("F")
    var sign = 1.0
    if text.startswith("-"):
        sign = -1.0
        text = text._sub_view(1, text._size)
    if _atof_is_nan(text):
        return _float_nan()
    if _atof_is_inf(text):
        return _float_inf() * sign
    var w = UInt64(0)
    var q = 0
    try:
        var parts = _atof_scan(text)
        w = parts[0]
        q = parts[1]
    except e:
        var message = String()
        message.write(_float_error(str), ". ", e)
        raise Error(message)
    if q >= -22 and q <= 22:
        if w <= (UInt64(1) << UInt64(53)):
            return _atof_clinger(w, q) * sign
    return _atof_lemire(w, q) * sign


# `std.os.PathLike` (re-exported there): a value that names a filesystem
# path. Declared here because the trait names `String` and this module loads
# before `std.os`.
# UTF-8 well-formedness (the Unicode table of valid byte sequences), for the
# validating `String(from_utf8=...)` constructor.
@inline(.nodebug)
def _is_valid_utf8(bytes: Span[UInt8, _]) -> Bool:
    var i = 0
    var n = len(bytes)
    while i < n:
        var lead = Int(bytes[i])
        if lead < 0x80:
            i += 1
            continue
        var width = 0
        var min_second = 0x80
        var max_second = 0xBF
        if lead >= 0xC2 and lead <= 0xDF:
            width = 2
        elif lead == 0xE0:
            width = 3
            min_second = 0xA0
        elif (lead >= 0xE1 and lead <= 0xEC) or lead == 0xEE or lead == 0xEF:
            width = 3
        elif lead == 0xED:
            width = 3
            max_second = 0x9F
        elif lead == 0xF0:
            width = 4
            min_second = 0x90
        elif lead >= 0xF1 and lead <= 0xF3:
            width = 4
        elif lead == 0xF4:
            width = 4
            max_second = 0x8F
        else:
            return False
        if i + width > n:
            return False
        var second = Int(bytes[i + 1])
        if second < min_second or second > max_second:
            return False
        var k = 2
        while k < width:
            var continuation = Int(bytes[i + k])
            if continuation < 0x80 or continuation > 0xBF:
                return False
            k += 1
        i += width
    return True


trait PathLike:
    def __fspath__(self) -> String:
        ...


# Upstream also declares `KeyElement`, a composition alias the bundle does
# not list, since a trait constant is no conformance-list entry (R2145);
# `Comparable` and `Hashable` answer its parts.
# `String` iterates through `__iter__` but is not `Iterable`, as upstream.
struct String(
    Boolable,
    Comparable,
    Defaultable,
    FloatableRaising,
    Hashable,
    ImplicitlyCopyable,
    IntableRaising,
    PathLike,
    Writable,
    Writer,
):
    comptime _InteriorOrigin[origin: Origin] = origin._get_owned_interior[
        "bytes"
    ]

    # Fields: the declared form of upstream's `String`. With `_flag_is_inline`
    # set in `_capacity_or_data` the String is inline: the fields' first
    # `_inline_capacity` bytes are its data, read through a byte view of the
    # struct. A buffer this String owns, shared with its copies under the
    # count before its data, has `_flag_is_ref_counted` set, the low bits
    # holding its capacity in 8-byte units; with neither flag the
    # String is static, pointing at a literal's bytes it never frees or
    # writes.
    var _ptr_or_data: Pointer[Byte, MutUntrackedOrigin]
    var _len_or_data: Int
    var _capacity_or_data: Int

    # Useful string aliases.
    comptime ascii_lowercase = "abcdefghijklmnopqrstuvwxyz"
    """All lowercase ASCII letters."""

    comptime ascii_uppercase = "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
    """All uppercase ASCII letters."""

    comptime ascii_letters = Self.ascii_lowercase + Self.ascii_uppercase
    """All ASCII letters (lowercase and uppercase)."""

    comptime digits = "0123456789"
    """All decimal digit characters."""

    comptime hex_digits = Self.digits + "abcdef" + "ABCDEF"
    """All hexadecimal digit characters."""

    comptime oct_digits = "01234567"
    """All octal digit characters."""

    comptime punctuation = """!"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"""
    """All ASCII punctuation characters."""

    comptime printable = Self.digits + Self.ascii_letters + Self.punctuation + " \t\n\r\v\f"
    """All printable ASCII characters."""

    comptime ASCII_LOWERCASE = Self.ascii_lowercase
    """Alias for `ascii_lowercase`."""

    comptime ASCII_UPPERCASE = Self.ascii_uppercase
    """Alias for `ascii_uppercase`."""

    comptime ASCII_LETTERS = Self.ascii_letters
    """Alias for `ascii_letters`."""

    comptime DIGITS = Self.digits
    """Alias for `digits`."""

    comptime HEX_DIGITS = Self.hex_digits
    """Alias for `hex_digits`."""

    comptime OCT_DIGITS = Self.oct_digits
    """Alias for `oct_digits`."""

    comptime PUNCTUATION = Self.punctuation
    """Alias for `punctuation`."""

    comptime PRINTABLE = Self.printable
    """Alias for `printable`."""

    # Upstream spells the width `bit_width_of[DType.int]()`; importing
    # `std.sys.info`, which imports this module, stops packaging (R592).
    # The bytes an inline String holds: three words less the capacity
    # word's top byte, which holds the flags and the 5-bit length.
    comptime _inline_capacity = 8 * 3 - 1
    # When _flag_has_nul_terminator is set, the byte past the end of the
    # string is known to be an accessible NUL terminator.
    comptime _flag_has_nul_terminator = 1 << (64 - 3)
    # When _flag_is_ref_counted is set, the string owns a mutable heap buffer.
    comptime _flag_is_ref_counted = 1 << (64 - 2)
    # When _flag_is_inline is set, the fields hold the string's bytes.
    comptime _flag_is_inline = 1 << (64 - 1)
    comptime _inline_length_start = 64 - 8
    comptime _inline_length_mask = 0b1_1111 << Self._inline_length_start
    # The bytes of an owned buffer's `Atomic[Int]` count, stored before the
    # data. Upstream spells it `size_of[Atomic[Int]]()`; `size_of` lives in
    # `std.sys.info`, which imports this module (R592).
    comptime _ref_count_size = 8

    # Upstream's deprecated public names for the representation constants,
    # without their `@deprecated` (R1925).
    comptime INLINE_CAPACITY = Self._inline_capacity
    comptime FLAG_HAS_NUL_TERMINATOR = Self._flag_has_nul_terminator
    comptime FLAG_IS_REF_COUNTED = Self._flag_is_ref_counted
    comptime FLAG_IS_INLINE = Self._flag_is_inline
    comptime INLINE_LENGTH_START = Self._inline_length_start
    comptime INLINE_LENGTH_MASK = Self._inline_length_mask
    comptime REF_COUNT_SIZE = Self._ref_count_size

    @inline(.nodebug)
    def __deinit__(deinit self):
        self._drop_ref()

    # An empty inline string; the pointer word is never read as a pointer.
    @inline(.nodebug)
    def __init__(out self):
        self._ptr_or_data = {unsafe_from_address = Int(0)}
        self._len_or_data = 0
        self._capacity_or_data = Self._flag_is_inline

    @inline(.nodebug)
    def __init__(out self, *, capacity_bytes: Int):
        if capacity_bytes <= Self._inline_capacity:
            self = Self()
        else:
            self._capacity_or_data = (capacity_bytes + 7) >> 3
            self._ptr_or_data = Self._alloc(self._capacity_or_data << 3)
            self._len_or_data = 0
            self._set_ref_counted()

    # Does not allocate: the String refers to the span's static bytes.
    @inline(.nodebug)
    @implicit
    def __init__(out self, data: StaticString, /):
        self._len_or_data = data._size
        self._ptr_or_data = data._data.unsafe_mut_cast[True]().unsafe_origin_cast[
            MutUntrackedOrigin
        ]()
        self._capacity_or_data = 0

    # Does not allocate: the String refers to the literal's static bytes,
    # which a NUL follows. `@implicit` lets a literal convert wherever the
    # nominal String is expected.
    @inline(.nodebug)
    @implicit
    def __init__(out self, data: StringLiteral, /):
        self._len_or_data = data.byte_length()
        self._ptr_or_data = data.ptr().unsafe_mut_cast[True]().unsafe_origin_cast[
            MutUntrackedOrigin
        ]()
        self._capacity_or_data = Self._flag_has_nul_terminator

    # Upstream's sequence of `Writable` arguments. Its body sizes the buffer
    # first; this writes through `VariadicPack._write_to` alone.
    def __init__[
        *Ts: Writable,
    ](out self, *args: *Ts, sep: StaticString = "", end: StaticString = ""):
        self = String()
        args._write_to(self, end=end, sep=sep)

    # Length without initialization: the caller writes every byte in
    # `[0, length)` through `unsafe_ptr_mut()` before the text is read.
    @inline(.nodebug)
    def __init__(out self, *, unsafe_uninit_length: Int):
        self = Self(capacity_bytes=unsafe_uninit_length)
        self._set_byte_length(unsafe_uninit_length)

    # Upstream's constructor from a NUL-terminated UTF-8 pointer (a C string
    # a libc call returned): the bytes up to the terminator are copied.
    def __init__(out self, *, unsafe_from_utf8_ptr: Pointer[UInt8, _]):
        var length = Int(external_call["strlen", UInt](unsafe_from_utf8_ptr))
        self = Self(unsafe_uninit_length=length)
        # The source is usually C-owned memory (a `getenv`/`readdir`/`strerror`
        # result), so the bytes are copied by libc rather than read through
        # the provenance-guarded pointer loads.
        var copied = external_call["memcpy", Pointer[UInt8, MutUntrackedOrigin]](
            self.unsafe_ptr_mut(), unsafe_from_utf8_ptr, UInt(length)
        )

    # Upstream's validating constructor from UTF-8 bytes (a file read).
    def __init__(out self, *, from_utf8: Span[UInt8, _]) raises:
        if not _is_valid_utf8(from_utf8):
            raise Error("Cannot construct a String from invalid UTF-8 data")
        var length = len(from_utf8)
        self = Self(unsafe_uninit_length=length)
        var dest = self.unsafe_ptr_mut()
        var i = 0
        while i < length:
            dest[i] = from_utf8[i]
            i += 1

    # An inline string stays inline and a static one static; an owned buffer
    # is shared, its reference count bumped.
    @inline(.nodebug)
    def __init__(out self, *, copy: Self):
        self._ptr_or_data = copy._ptr_or_data
        self._len_or_data = copy._len_or_data
        self._capacity_or_data = copy._capacity_or_data
        self._add_ref()

    def copy(self) -> Self:
        return String(copy: self)

    def __init__(out self, *, deinit move: Self):
        self._ptr_or_data = move._ptr_or_data
        self._len_or_data = move._len_or_data
        self._capacity_or_data = move._capacity_or_data

    @inline(.nodebug)
    def capacity_bytes(self) -> Int:
        if self._is_inline():
            return Self._inline_capacity
        if not self._is_ref_counted():
            return self._len_or_data
        return self._capacity_or_data << 3

    @inline(.nodebug)
    def _set_nul_terminated(mut self):
        self._capacity_or_data |= Self._flag_has_nul_terminator

    @inline(.nodebug)
    def _has_nul_terminator(self) -> Bool:
        return Bool(UInt64(self._capacity_or_data) & UInt64(Self._flag_has_nul_terminator))

    @inline(.nodebug)
    def _clear_nul_terminator(mut self):
        self._capacity_or_data &= ~Self._flag_has_nul_terminator

    @inline(.nodebug)
    def _is_inline(self) -> Bool:
        return Bool(UInt64(self._capacity_or_data) & UInt64(Self._flag_is_inline))

    def _inline_string(mut self):
        var length = self.byte_length()
        var new_string = Self()
        new_string._set_byte_length(length)
        var dst = Pointer(to=new_string).unsafe_bitcast[Byte]()
        var src = self.unsafe_ptr()
        for i in range(length):
            dst[unsafe_offset=i] = src[unsafe_offset=i]
        self = new_string^

    @inline(.nodebug)
    def _set_ref_counted(mut self):
        self._capacity_or_data |= Self._flag_is_ref_counted

    @inline(.nodebug)
    def _is_ref_counted(self) -> Bool:
        return Bool(UInt64(self._capacity_or_data) & UInt64(Self._flag_is_ref_counted))

    # The count's helpers view it in place, where upstream's `_is_unique`
    # and `_add_ref` read it through `_refcount()`, a
    # `ref[self._ptr_or_data.origin] Atomic[Int]`: an `Atomic` in a String
    # method signature stops packaging (R2615), and the origin checker
    # rejects that return (R2616).
    @inline(.nodebug)
    def _is_unique(mut self) -> Bool:
        if UInt64(self._capacity_or_data) & UInt64(Self._flag_is_ref_counted):
            var refcount = self._ptr_or_data.unsafe_offset(
                -Self._ref_count_size
            ).unsafe_bitcast[Atomic[Int]]()
            return refcount[].load[ordering=Ordering.relaxed]() == 1
        else:
            return False

    @inline(.nodebug)
    def _add_ref(mut self):
        comptime if not CurrentPlugin.supports_atomic_rmw[DType.int]:
            # No-op where the refcount's atomics don't lower (64-bit on
            # Metal), as upstream's.
            return
        if self._capacity_or_data & Self._flag_is_ref_counted:
            var refcount = self._ptr_or_data.unsafe_offset(
                -Self._ref_count_size
            ).unsafe_bitcast[Atomic[Int]]()
            _ = refcount[].fetch_add[ordering=Ordering.relaxed](1)

    @inline(.nodebug)
    def _drop_ref(mut self):
        comptime if not CurrentPlugin.supports_atomic_rmw[DType.int]:
            return
        if self._capacity_or_data & Self._flag_is_ref_counted:
            var ptr = self._ptr_or_data.unsafe_offset(-Self._ref_count_size)
            var refcount = ptr.unsafe_bitcast[Atomic[Int]]()
            if refcount[].fetch_sub[ordering=.release](1) == 1:
                fence[ordering=.acquire]()
                dealloc(
                    ThinAllocation(unsafe_owned_ptr=ptr).unsafe_with_layout(
                        Layout[Byte](count=self.capacity_bytes() + Self._ref_count_size)
                    )
                )

    @staticmethod
    def _alloc(capacity: Int) -> Pointer[Byte, MutUntrackedOrigin]:
        var ptr = alloc(Layout[Byte](count=capacity + Self._ref_count_size)).unsafe_leak()
        # Upstream writes it `init_with=lambda () -> Atomic[Int]:
        # Atomic[Int](1)`, whose annotation names no import yet (R210).
        ptr.unsafe_bitcast[Atomic[Int]]().unsafe_write(Atomic[Int](1))
        return ptr.unsafe_offset(Self._ref_count_size)

    # 2026-08 stabilization: reserve at least the requested capacity; a
    # current capacity at or above it is a no-op.
    def reserve_bytes(mut self, new_capacity_bytes: Int, /):
        if new_capacity_bytes <= self.capacity_bytes():
            return
        self._realloc_mutable(new_capacity_bytes)

    # Moves the bytes into a new buffer that only this string owns. Growth at
    # least doubles the capacity to avoid O(n^2) appends. A call that only
    # un-shares the buffer keeps the capacity.
    def _realloc_mutable(mut self, capacity: Int):
        var byte_len = self.byte_length()
        var old_capacity = self.capacity_bytes()
        var target = old_capacity
        if capacity > old_capacity:
            target = old_capacity * 2
            if target < capacity:
                target = capacity
        var new_capacity = (target + 7) >> 3
        var new_ptr = Self._alloc(new_capacity << 3)
        var i = 0
        if self._is_unique():
            while i < byte_len:
                # Move rather than read: a never-written byte (an
                # `unsafe_uninit_length` slot) forwards its state instead of
                # trapping on the VM. A shared buffer's bytes were all
                # written before it was copied, and its other owners still
                # read them.
                new_ptr[i] = self._ptr_or_data.unsafe_offset(i).unsafe_take_pointee()
                i += 1
        else:
            while i < byte_len:
                new_ptr[i] = self.unsafe_ptr()[i]
                i += 1
        self._drop_ref()
        self._len_or_data = byte_len
        self._ptr_or_data = new_ptr
        self._capacity_or_data = new_capacity
        self._set_ref_counted()

    # No `__len__`: a UTF-8 length is ambiguous (upstream `@unavailable`);
    # spell the unit — `byte_length()`, `len(s.codepoints())`, or
    # `len(s.graphemes())`.
    def byte_length(self) -> Int:
        if self._is_inline():
            return Int(
                UInt64(self._capacity_or_data & Self._inline_length_mask)
                >> UInt64(Self._inline_length_start)
            )
        return self._len_or_data

    # The caller guarantees the buffer holds `new_len` initialized bytes.
    def _set_byte_length(mut self, new_len: Int):
        if self._is_inline():
            self._capacity_or_data = (
                self._capacity_or_data & ~Self._inline_length_mask
            ) | (new_len << Self._inline_length_start)
        else:
            self._len_or_data = new_len

    @inline(.nodebug)
    def __eq__(self, other: Self) -> Bool:
        var length = self.byte_length()
        if length != other.byte_length():
            return False
        var i = 0
        while i < length:
            if Int(self.unsafe_ptr()[i]) != Int(other.unsafe_ptr()[i]):
                return False
            i += 1
        return True

    @inline(.nodebug)
    def __ne__(self, other: Self) -> Bool:
        return not (self == other)

    # Upstream compares an owned String against a view bytewise; the operator
    # selects this overload by the right operand's type.
    @inline(.nodebug)
    def __eq__(self, other: StringSpan) -> Bool:
        var length = self.byte_length()
        if length != other._size:
            return False
        var i = 0
        while i < length:
            if Int(self.unsafe_ptr()[i]) != Int(other._data[i]):
                return False
            i += 1
        return True

    @inline(.nodebug)
    def __ne__(self, other: StringSpan) -> Bool:
        return not (self == other)

    @inline(.nodebug)
    def __lt__(self, other: Self) -> Bool:
        var shared = self.byte_length()
        if other.byte_length() < shared:
            shared = other.byte_length()
        var i = 0
        while i < shared:
            if Int(self.unsafe_ptr()[i]) < Int(other.unsafe_ptr()[i]):
                return True
            if Int(other.unsafe_ptr()[i]) < Int(self.unsafe_ptr()[i]):
                return False
            i += 1
        return self.byte_length() < other.byte_length()

    def __le__(self, other: Self) -> Bool:
        return not (other < self)

    def __gt__(self, other: Self) -> Bool:
        return other < self

    def __ge__(self, other: Self) -> Bool:
        return not (self < other)

    @staticmethod
    def _add(lhs: Span[Byte, _], rhs: Span[Byte, _]) -> String:
        var lhs_len = len(lhs)
        var rhs_len = len(rhs)
        var result = String(unsafe_uninit_length=lhs_len + rhs_len)
        var result_ptr = result.unsafe_ptr_mut()
        var i = 0
        while i < lhs_len:
            result_ptr[i] = lhs[i]
            i += 1
        var j = 0
        while j < rhs_len:
            result_ptr[lhs_len + j] = rhs[j]
            j += 1
        return result^

    def __add__(self, other: StringSlice) -> String:
        return Self._add(self.as_bytes(), other.as_bytes())

    def __radd__(self, other: StringSlice[_]) -> String:
        return Self._add(other.as_bytes(), self.as_bytes())

    # Appends in place while the buffer has room; growth goes through
    # `unsafe_ptr_mut`, which reallocates only a static or full buffer.
    def _iadd(mut self, other: Span[Byte, _]):
        var other_len = len(other)
        if other_len == 0:
            return
        var old_len = self.byte_length()
        var new_len = old_len + other_len
        var dest = self.unsafe_ptr_mut(new_len).unsafe_offset(old_len)
        var i = 0
        while i < other_len:
            dest[i] = other[i]
            i += 1
        self._set_byte_length(new_len)
        self._clear_nul_terminator()

    def __iadd__(mut self, other: StringSpan):
        self._iadd(other.as_bytes())

    @inline(.nodebug)
    def __bool__(self) -> Bool:
        return self.byte_length() > 0

    def __mul__(self, n: Int) -> String:
        return StringSpan(self) * n

    # `Writer` conformance: `s.write(a, b, ...)` appends each argument's
    # written text to this buffer (amortized doubling growth).
    def write_string(mut self, string: StringSpan):
        self._iadd(string.as_bytes())

    def write[*Ts: Writable](mut self, *args: *Ts):
        comptime for i in range(args.__len__()):
            args[i].write_to(self)

    def write[T: Writable](mut self, value: T):
        value.write_to(self)

    def format[*Ts: Writable](self, *args: *Ts) raises -> String:
        return _FormatUtils.format(self, *args)

    # The result APIs (search, affix tests, replace, split, case, predicates,
    # justification, and the strip family) live on `StringSpan` in upstream's
    # shape; every String spelling forwards through a view of this buffer.
    # Needle/affix/separator arguments are `StringSpan`s: a String or a
    # literal converts implicitly.
    def __contains__(self, sub: StringSpan) -> Bool:
        return StringSpan(self).__contains__(sub)

    def find(self, substr: StringSpan, start: Int = 0) -> Optional[Int]:
        return StringSpan(self).find(substr, start)

    def rfind(self, substr: StringSpan, start: Int = 0) -> Optional[Int]:
        return StringSpan(self).rfind(substr, start=start)

    def count(self, substr: StringSpan) -> Int:
        return StringSpan(self).count(substr)

    def startswith(self, prefix: StringSpan, start: Int = 0, end: Int = -1) -> Bool:
        return StringSpan(self).startswith(prefix, start, end)

    def endswith(self, suffix: StringSpan, start: Int = 0, end: Int = -1) -> Bool:
        return StringSpan(self).endswith(suffix, start, end)

    def replace(self, old: StringSpan, new: StringSpan) -> String:
        return StringSpan(self).replace(old, new)

    # Joins the written text of `elems` with this string between them; a
    # `List[T]` argument converts through Span's implicit constructor.
    def join[T: Copyable & Writable](self, elems: Span[T, _]) -> String:
        var result = String()
        var i = 0
        while i < len(elems):
            if i > 0:
                result._append_bytes_of(self, 0, self.byte_length())
            result.write(elems[i])
            i += 1
        return result^

    # Eager owned pieces rather than current Mojo's borrowed StringSpan
    # views (the recorded eager-result divergence); upstream's four overloads.
    @inline(.always)
    def split(self, sep: StringSpan) -> List[String]:
        return StringSpan(self).split(sep)

    @inline(.always)
    def split(self, sep: StringSpan, maxsplit: Int) -> List[String]:
        return StringSpan(self).split(sep, maxsplit)

    @inline(.always)
    def split(self, sep: NoneType = None) -> List[String]:
        return StringSpan(self).split()

    @inline(.always)
    def split(self, sep: NoneType = None, *, maxsplit: Int) -> List[String]:
        return StringSpan(self).split(maxsplit=maxsplit)

    def splitlines(self, keepends: Bool = False) -> List[String]:
        return StringSpan(self).splitlines(keepends)

    def upper(self) -> String:
        return StringSpan(self).upper()

    def lower(self) -> String:
        return StringSpan(self).lower()

    def isupper(self) -> Bool:
        return StringSpan(self).isupper()

    def islower(self) -> Bool:
        return StringSpan(self).islower()

    def is_ascii_whitespace(self) -> Bool:
        return StringSpan(self).is_ascii_whitespace()

    def is_ascii_digit(self) -> Bool:
        return StringSpan(self).is_ascii_digit()

    def is_ascii_printable(self) -> Bool:
        return StringSpan(self).is_ascii_printable()

    def ascii_rjust(self, width: Int, fillchar: StringSpan = " ") -> String:
        return StringSpan(self).ascii_rjust(width, fillchar)

    def ascii_ljust(self, width: Int, fillchar: StringSpan = " ") -> String:
        return StringSpan(self).ascii_ljust(width, fillchar)

    def ascii_center(self, width: Int, fillchar: StringSpan = " ") -> String:
        return StringSpan(self).ascii_center(width, fillchar)

    # Byte access: a borrowed `Span[Byte]` over the buffer and the raw
    # pointer into the string's owned bytes, both at the `self["bytes"]`
    # interior, so any mutation of the string invalidates them.
    def as_bytes(ref self) -> Span[Byte, Self._InteriorOrigin[origin_of(self)]]:
        return Span[Byte, Self._InteriorOrigin[origin_of(self)]](
            unsafe_ptr=self.unsafe_ptr(), length=self.byte_length()
        )

    # The whole string as an interior-origin view: every view-returning
    # accessor derives from it, so its views are invalidated when the string
    # is mutated.
    def _interior_slice(ref self) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        return StringSpan(unsafe_from_utf8=self.as_bytes())

    @inline(.nodebug)
    def unsafe_ptr(ref self) -> Pointer[Byte, Self._InteriorOrigin[origin_of(self)]]:
        if self._is_inline():
            # The string itself holds the data.
            return Pointer(to=self).unsafe_bitcast[Byte]().unsafe_origin_cast[
                Self._InteriorOrigin[origin_of(self)]
            ]()
        return Pointer[Byte, Self._InteriorOrigin[origin_of(self)]](
            _mlir_value=self._ptr_or_data._mlir_value
        )

    # Upstream's mutable byte pointer to bytes this String alone owns,
    # holding at least `capacity` bytes (0 is no growth), so the caller may
    # write through it: a capacity that fits inline inlines a static string,
    # and a larger one copies it out first.
    def unsafe_ptr_mut(
        mut self, capacity: Int = 0
    ) -> Pointer[Byte, Self._InteriorOrigin[origin_of(self)]]:
        var new_cap = self.capacity_bytes()
        if capacity > new_cap:
            new_cap = capacity
        if new_cap <= Self._inline_capacity:
            if not self._is_inline():
                self._inline_string()
        elif not self._is_unique() or new_cap > self.capacity_bytes():
            self._realloc_mutable(new_cap)
        return self.unsafe_ptr().unsafe_origin_cast[Self._InteriorOrigin[origin_of(self)]]()

    # Upstream's C-string view: writes a NUL terminator past the text unless
    # `_flag_has_nul_terminator` records one (the byte is not part of the
    # string and every mutation may overwrite it, so the view is taken fresh
    # at each call site) and views the buffer as `c_char` bytes.
    @inline(.always)
    def as_c_string_span(
        mut self,
    ) -> CStringSpan[ImmOrigin(Self._InteriorOrigin[origin_of(self)])]:
        if not self._has_nul_terminator():
            var length = self.byte_length()
            var ptr = self.unsafe_ptr_mut(capacity=length + 1)
            ptr[length] = 0
            self._set_nul_terminated()
        return CStringSpan(
            unsafe_from_ptr=self.unsafe_ptr().unsafe_bitcast[Int8]().as_imm()
        )

    # `os.PathLike`: a String is its own filesystem path.
    @inline(.nodebug)
    def __fspath__(self) -> String:
        return self

    # Grow with `fill_byte` (ASCII only) or shrink to a codepoint boundary;
    # violations abort with upstream's assertion texts.
    def resize(mut self, length: Int, fill_byte: UInt8 = 0):
        if Int(fill_byte) >= 128:
            abort("Fill byte is the start of a multi-byte character.")
        self._clear_nul_terminator()
        var old_len = self.byte_length()
        if length > old_len:
            var ptr = self.unsafe_ptr_mut(length)
            var i = old_len
            while i < length:
                ptr[i] = fill_byte
                i += 1
        elif not self._is_codepoint_boundary(length):
            var message = String()
            message.write(
                "String shrunk to length ", length, " which does not lie on a codepoint boundary."
            )
            abort(message)
        self._set_byte_length(length)

    # Grow leaving the new bytes uninitialized (written through
    # `unsafe_ptr_mut()`), or shrink to a codepoint boundary.
    def resize(mut self, *, unsafe_uninit_length: Int):
        self._clear_nul_terminator()
        if unsafe_uninit_length > self.capacity_bytes():
            self.reserve_bytes(unsafe_uninit_length)
        elif unsafe_uninit_length < self.byte_length() and not self._is_codepoint_boundary(unsafe_uninit_length):
            var message = String()
            message.write(
                "String shrunk to length ",
                unsafe_uninit_length,
                " which does not lie on a codepoint boundary.",
            )
            abort(message)
        self._set_byte_length(unsafe_uninit_length)

    def append(mut self, codepoint: Codepoint):
        self._iadd(codepoint._text.as_bytes())

    # Numeric parsing through the free `atol`/`atof` (`Int(s)` / `Float64(s)`).
    def __int__(self) raises -> Int:
        return atol(self)

    def __float__(self) raises -> Float64:
        return atof(self)

    # Codepoint-level iteration: decoded `Codepoint` values, borrowed
    # single-codepoint sub-views, and the grapheme-cluster views ordinary
    # iteration yields.
    def codepoints(self) -> CodepointsIter[Self._InteriorOrigin[origin_of(self)]]:
        return CodepointsIter[Self._InteriorOrigin[origin_of(self)]](self._interior_slice())

    def codepoint_slices(self) -> CodepointSliceIter[Self._InteriorOrigin[origin_of(self)]]:
        return CodepointSliceIter[Self._InteriorOrigin[origin_of(self)]](self._interior_slice())

    def graphemes(self) -> GraphemeSliceIter[Self._InteriorOrigin[origin_of(self)]]:
        return GraphemeSliceIter[Self._InteriorOrigin[origin_of(self)]](self._interior_slice())

    # The strip family returns views borrowing this String's owned bytes
    # (`_get_owned_interior["bytes"]`, upstream's origin), so a call assigned
    # straight back over the String is rejected while a plain `StringSpan(s)`
    # view of it is not.
    def strip(self) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        return StringSpan(self).strip()

    def strip(self, chars: StringSpan) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        return StringSpan(self).strip(chars)

    def lstrip(self) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        return StringSpan(self).lstrip()

    def lstrip(self, chars: StringSpan) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        return StringSpan(self).lstrip(chars)

    def rstrip(self) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        return StringSpan(self).rstrip()

    def rstrip(self, chars: StringSpan) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        return StringSpan(self).rstrip(chars)

    def removeprefix(self, prefix: StringSpan, /) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        return StringSpan(self).removeprefix(prefix)

    def removesuffix(self, suffix: StringSpan, /) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        return StringSpan(self).removesuffix(suffix)

    # Append `count` bytes of `src` from byte offset `start` through
    # `_iadd`. The result builders on `StringSpan` accumulate into a String
    # through this.
    def _append_bytes_of(mut self, src: StringSpan, start: Int, count: Int):
        var view = src
        view._data = view._data.unsafe_offset(start)
        view._size = count
        self._iadd(view.as_bytes())

    # A borrowed view over bytes `[start, end)` of this buffer.
    def _byte_view(self, start: Int, end: Int) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        var view = StringSpan(self)
        view._data = view._data.unsafe_offset(start)
        view._size = end - start
        return view^

    # Byte helpers the iterators and the numeric parsers still call on an
    # owned String; the view owns the algorithms.
    def _scalar_at(self, at: Int, width: Int) -> Int:
        return StringSpan(self)._scalar_at(at, width)

    def _lead_width(self, lead: Int) -> Int:
        return StringSpan(self)._lead_width(lead)

    def _is_posix_space_byte(self, b: Int) -> Bool:
        return StringSpan(self)._is_posix_space_byte(b)

    @stable(since="1.3")
    def __hash__[H: Hasher](self, mut hasher: H):
        hasher.update(StringSpan(self))

    @inline(.always)
    def __getitem__(self, *, byte: Int) raises -> Byte:
        if byte < 0:
            raise Error("String byte index out of range")
        if byte >= self.byte_length():
            raise Error("String byte index out of range")
        return self.unsafe_ptr()[byte]

    # Codepoint and grapheme indexing and counting live on the view;
    # counting never raises (upstream), indexing raises on a bad index.
    def __getitem__(self, *, codepoint: Int) raises -> Codepoint:
        var view = StringSpan(self)
        return view[codepoint=codepoint]

    @inline(.always)
    def count_codepoints(self) -> Int:
        return StringSpan(self).count_codepoints()

    @inline(.always)
    def __getitem__(self, *, grapheme: Int) raises -> Self:
        var view = StringSpan(self)
        return view[grapheme=grapheme]

    def count_graphemes(self) -> Int:
        return StringSpan(self).count_graphemes()

    # Ordinary String iteration yields borrowed grapheme-cluster StringSpan
    # views (current Mojo); `__reversed__` walks the clusters back to front.
    def __iter__(self) -> GraphemeSliceIter[Self._InteriorOrigin[origin_of(self)]]:
        return GraphemeSliceIter[Self._InteriorOrigin[origin_of(self)]](self._interior_slice())

    def __reversed__(self) -> GraphemeSliceIter[Self._InteriorOrigin[origin_of(self)], False]:
        return GraphemeSliceIter[Self._InteriorOrigin[origin_of(self)], False](
            self._interior_slice()
        )

    def codepoint_slices_reversed(
        self,
    ) -> CodepointSliceIter[Self._InteriorOrigin[origin_of(self)], False]:
        return CodepointSliceIter[Self._InteriorOrigin[origin_of(self)], False](
            self._interior_slice()
        )

    def graphemes_reversed(
        self,
    ) -> GraphemeSliceIter[Self._InteriorOrigin[origin_of(self)], False]:
        return GraphemeSliceIter[Self._InteriorOrigin[origin_of(self)], False](
            self._interior_slice()
        )

    def bytes(self) -> _BytesIter[Self._InteriorOrigin[origin_of(self)]]:
        return _BytesIter(self._interior_slice(), 0)

    # The views before and after the `n`-th grapheme-cluster boundary, as
    # immutable views of this String's `self["bytes"]` interior.
    def split_at_grapheme(
        self, n: Int
    ) -> Tuple[
        StringSpan[ImmOrigin(Self._InteriorOrigin[origin_of(self)])],
        StringSpan[ImmOrigin(Self._InteriorOrigin[origin_of(self)])],
    ]:
        return self._interior_slice().split_at_grapheme(n)

    # Strict keyword slices (current Mojo bounds): positional String slicing
    # was removed upstream, so byte and codepoint ranges are spelled
    # explicitly and violations abort. Byte endpoints must fall on UTF-8
    # codepoint boundaries; the result is a borrowed `StringSpan` view of
    # this String's buffer.
    @inline(.always)
    def __getitem__(ref self, *, byte: ContiguousSlice) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        var start = byte.start.or_else(0)
        var end = byte.end.or_else(self.byte_length())
        check_slice_bounds(start, end, self.byte_length())
        if not self._is_codepoint_boundary(start):
            abort("String byte slice endpoint is not a codepoint boundary")
        if not self._is_codepoint_boundary(end):
            abort("String byte slice endpoint is not a codepoint boundary")
        var view = StringSpan[Self._InteriorOrigin[origin_of(self)]](
            unsafe_from_utf8=Span[Byte, Self._InteriorOrigin[origin_of(self)]](
                unsafe_ptr=self.unsafe_ptr(), length=self.byte_length()
            )
        )
        view._data = view._data.unsafe_offset(start)
        view._size = end - start
        return view^

    @inline(.always)
    def __getitem__(ref self, *, codepoint: ContiguousSlice) -> StringSpan[Self._InteriorOrigin[origin_of(self)]]:
        var view = StringSpan[Self._InteriorOrigin[origin_of(self)]](
            unsafe_from_utf8=Span[Byte, Self._InteriorOrigin[origin_of(self)]](
                unsafe_ptr=self.unsafe_ptr(), length=self.byte_length()
            )
        )
        var total = view.count_codepoints()
        var start = codepoint.start.or_else(0)
        var end = codepoint.end.or_else(total)
        check_slice_bounds(start, end, total)
        var start_byte = view._codepoint_offset(start)
        var end_byte = view._codepoint_offset(end)
        view._data = view._data.unsafe_offset(start_byte)
        view._size = end_byte - start_byte
        return view^

    # Whether `offset` falls between UTF-8 sequences (or at either buffer
    # end): a continuation byte marks an interior position.
    def _is_codepoint_boundary(self, offset: Int) -> Bool:
        if offset == 0 or offset == self.byte_length():
            return True
        var b = Int(self.unsafe_ptr()[offset])
        if b < 128:
            return True
        return b >= 192

    def _with_bytes(self, start: Int, count: Int) -> Self:
        var result = String(unsafe_uninit_length=count)
        var dest = result.unsafe_ptr_mut()
        var i = 0
        while i < count:
            dest[i] = self.unsafe_ptr()[start + i]
            i += 1
        return result^

    def write_to(self, mut writer: Some[Writer]):
        writer.write_string(StringSpan(self))

    # Upstream's single-quoted repr with backslash escapes for `\\`, `'`,
    # newline, tab, and carriage return.
    def write_repr_to(self, mut writer: Some[Writer]):
        var out = String("'")
        var run_start = 0
        var i = 0
        while i < self.byte_length():
            var b = Int(self.unsafe_ptr()[i])
            if b == 92 or b == 39 or b == 10 or b == 9 or b == 13:
                out._append_bytes_of(self, run_start, i - run_start)
                if b == 92:
                    out._append_bytes_of("\\\\", 0, 2)
                elif b == 39:
                    out._append_bytes_of("\\'", 0, 2)
                elif b == 10:
                    out._append_bytes_of("\\n", 0, 2)
                elif b == 9:
                    out._append_bytes_of("\\t", 0, 2)
                else:
                    out._append_bytes_of("\\r", 0, 2)
                run_start = i + 1
            i += 1
        out._append_bytes_of(self, run_start, self.byte_length() - run_start)
        out._append_bytes_of("'", 0, 1)
        writer.write(out)

# A decoded Unicode scalar together with its character text.  Produced by
# `String.__getitem__(*, codepoint=...)`, which transfers the owned bytes, or by the public
# `Codepoint.from_u32(scalar)` (Mojito is Int-based), which UTF-8-encodes
# the scalar in ordinary library code through runtime `Byte(Int)`
# conversions.
struct Codepoint(Comparable, ImplicitlyCopyable, Intable, Movable, Writable):
    var _scalar: Int
    var _text: String

    def __init__(out self, scalar: Int, *, var text: String):
        self._scalar = scalar
        self._text = text^

    # Upstream's unchecked scalar constructor: the caller guarantees a valid
    # Unicode scalar value.
    @inline(.always)
    def __init__(out self, *, unsafe_unchecked_codepoint: UInt32):
        self._scalar = Int(unsafe_unchecked_codepoint)
        self._text = Codepoint._encode_utf8(self._scalar)

    # A single byte is always a valid scalar (U+0000 through U+00FF).
    @inline(.always)
    def __init__(out self, codepoint: UInt8):
        self._scalar = Int(codepoint)
        self._text = Codepoint._encode_utf8(self._scalar)

    # A single-codepoint literal, checked when the program is compiled.
    @inline(.nodebug)
    def __init__(out self, lit: StringLiteral):
        comptime sl: StringLiteral[lit.value] = {}
        comptime if sl.byte_length() > 0:
            comptime span = StaticString(sl)
            comptime num_bytes = span._lead_width(Int(span._data[0]))
            comptime assert sl.byte_length() == Int(
                num_bytes
            ), "input string must be one character"
            self = Codepoint(span._scalar_at(0, num_bytes), text=String(sl))
        else:
            comptime assert False, "Cannot construct an empty codepoint"

    # A string holding exactly one codepoint.
    def __init__(out self, string: StringSpan) raises:
        var byte_length = string.byte_length()
        if byte_length == 0:
            raise Error(
                "ord() expected a single codepoint, but got an empty string"
            )
        var span = StringSpan[ImmOrigin(string.origin)](string)
        var num_bytes = span._lead_width(Int(span._data[0]))
        if num_bytes != byte_length:
            raise Error(
                t"ord() expected a single codepoint, but got a string of"
                t" {string.count_codepoints()} codepoints: '{string}'"
            )
        self = Codepoint(span._scalar_at(0, num_bytes), text=String(string))

    # The public scalar constructor: absent for negatives, the surrogate
    # range, and values beyond U+10FFFF.
    @staticmethod
    def from_u32(scalar: Int) -> Optional[Codepoint]:
        if scalar < 0:
            return Optional[Codepoint]()
        if scalar >= 0xD800 and scalar <= 0xDFFF:
            return Optional[Codepoint]()
        if scalar > 0x10FFFF:
            return Optional[Codepoint]()
        var text = Codepoint._encode_utf8(scalar)
        return Optional[Codepoint](Codepoint(scalar, text: text^))

    # UTF-8-encode a valid Unicode scalar into a fresh String byte buffer:
    # the lead byte carries the sequence width, continuations carry six bits
    # each.
    @staticmethod
    def _encode_utf8(scalar: Int) -> String:
        var width = 4
        if scalar < 0x80:
            width = 1
        elif scalar < 0x800:
            width = 2
        elif scalar < 0x10000:
            width = 3
        var result = String(unsafe_uninit_length=width)
        var dest = result.unsafe_ptr_mut()
        if width == 1:
            dest[0] = Byte(scalar)
        elif width == 2:
            dest[0] = Byte(192 + scalar // 64)
            dest[1] = Byte(128 + scalar % 64)
        elif width == 3:
            dest[0] = Byte(224 + scalar // 4096)
            dest[1] = Byte(128 + (scalar // 64) % 64)
            dest[2] = Byte(128 + scalar % 64)
        else:
            dest[0] = Byte(240 + scalar // 262144)
            dest[1] = Byte(128 + (scalar // 4096) % 64)
            dest[2] = Byte(128 + (scalar // 64) % 64)
            dest[3] = Byte(128 + scalar % 64)
        return result^

    @inline(.always)
    def __int__(self) -> Int:
        return self._scalar

    @inline(.always)
    def is_ascii(self) -> Bool:
        return self._scalar < 128

    def is_ascii_digit(self) -> Bool:
        return self._scalar >= 48 and self._scalar <= 57

    # The default "C" locale: `A`-`Z` / `a`-`z` only.
    def is_ascii_upper(self) -> Bool:
        return self._scalar >= 65 and self._scalar <= 90

    def is_ascii_lower(self) -> Bool:
        return self._scalar >= 97 and self._scalar <= 122

    @inline(.always)
    def is_ascii_printable(self) -> Bool:
        return self._scalar >= 32 and self._scalar <= 126

    # POSIX space: `" \t\n\v\f\r\x1c\x1d\x1e"`.
    def is_posix_space(self) -> Bool:
        var c = self._scalar
        return c == 32 or (c >= 9 and c <= 13) or (c >= 28 and c <= 30)

    # Python's universal separators: POSIX space plus U+0085, U+2028, U+2029.
    @inline(.always)
    def is_python_space(self) -> Bool:
        return self.is_posix_space() or self._scalar == 0x85 or self._scalar == 0x2028 or self._scalar == 0x2029

    @inline(.always)
    def utf8_byte_length(self) -> Int:
        if self._scalar < 0x80:
            return 1
        if self._scalar < 0x800:
            return 2
        if self._scalar < 0x10000:
            return 3
        return 4

    def __eq__(self, other: Self) -> Bool:
        return self._scalar == other._scalar

    def __ne__(self, other: Self) -> Bool:
        return self._scalar != other._scalar

    def __lt__(self, other: Self) -> Bool:
        return self._scalar < other._scalar

    def __le__(self, other: Self) -> Bool:
        return self._scalar <= other._scalar

    def __gt__(self, other: Self) -> Bool:
        return self._scalar > other._scalar

    def __ge__(self, other: Self) -> Bool:
        return self._scalar >= other._scalar

    def write_to(self, mut writer: Some[Writer]):
        writer.write(self._text)

    # Upstream's `FormatStruct(writer, "Codepoint").fields(self._scalar_value)`.
    def write_repr_to(self, mut writer: Some[Writer]):
        writer.write("Codepoint(", self._scalar, ")")


comptime StringSlice = StringSpan
"""The former name of `StringSpan`, kept as upstream keeps it."""

comptime StaticString = StringSpan[ImmStaticOrigin]
"""An immutable static string span."""


# A borrowed byte view over a String's UTF-8 buffer: current Mojo's
# `StringSpan` (upstream also accepts the older `StringSlice` spelling;
# Mojito emits `StringSpan`). Constructing it from a String lends the
# String's place, so the source stays alive while any view lives and
# mutation conflicts. Keyword indexing mirrors String's vocabulary, and the
# strict keyword slices — including the grapheme slice String itself does
# not offer — return sub-views of the same buffer. The result APIs (search,
# affix tests, replace, split, case, predicates, justification, strip) live
# here and `String` forwards to them, as upstream, including the codepoint
# and grapheme scans (indexing, counting, slicing, forward and reverse
# iteration) that run in place over this buffer. Upstream's
# `@__transparent_wrapper` is omitted: it needs the one field upstream's
# span stores, a `Span[Byte, origin]`, where this one stores a pointer and
# a length (R1916).
struct StringSpan[mut: Bool, //, origin: Origin[mut=mut]](
    Boolable,
    Defaultable,
    Equatable,
    FloatableRaising,
    Hashable,
    ImplicitlyCopyable,
    IntableRaising,
    PathLike,
    Writable,
):
    comptime Immutable = StringSpan[ImmOrigin(Self.origin)]
    var _data: Pointer[Byte, Self.origin._get_owned_interior["bytes"]]
    var _size: Int

    # The empty view, over the empty literal's bytes.
    @inline(.always)
    def __init__(out self):
        self._data = Pointer[Byte, origin._get_owned_interior["bytes"]](
            _mlir_value="".ptr()._mlir_value
        )
        self._size = 0

    @implicit
    def __init__(out self, ref [Self.origin] src: String):
        self._data = src.unsafe_ptr().unsafe_origin_cast[
            origin._get_owned_interior["bytes"]
        ]()
        self._size = src.byte_length()

    # Upstream's implicit immutable view of any string span (upstream:
    # `other: StringSpan, out self: StringSpan[ImmOrigin(other.origin)]`).
    @inline(.always)
    @implicit
    def __init__[
        other_mut: Bool, //, other_origin: Origin[mut=other_mut]
    ](
        other: StringSpan[other_origin],
        out self: StringSpan[ImmOrigin(other_origin)],
    ):
        self = rebind[StringSpan[ImmOrigin(other_origin)]](other)

    @inline(.always)
    def __init__(out self, *, unsafe_from_utf8: Span[Byte, Self.origin]):
        """Construct a new `StringSpan` from a sequence of UTF-8 encoded bytes.

        Args:
            unsafe_from_utf8: A `Span[Byte]` encoded in UTF-8.

        Safety:
            `unsafe_from_utf8` MUST be valid UTF-8 encoded data.
        """
        self._data = unsafe_from_utf8.unsafe_ptr().unsafe_origin_cast[
            origin._get_owned_interior["bytes"]
        ]()
        self._size = unsafe_from_utf8.__len__()

    # Upstream's `!kgen.string` initializer, which takes the address
    # `pop.string.address` gives as the `Pointer` itself, where upstream's
    # wraps the `!kgen.pointer` it gives with `unsafe_bitcast[Byte]()` (R2202).
    @doc_hidden
    @inline(.always)
    def __init__(out self: StaticString, _kgen: __mlir_type.`!kgen.string`):
        # FIXME(MSTDL-160): !kgen.string's are not guaranteed to be UTF-8
        # encoded, they can be arbitrary binary data.
        var length: Int = Int(mlir_value=__mlir_op.`pop.string.size`(_kgen))
        self._data = __mlir_op.`pop.string.address`(_kgen)
        self._size = length

    @inline(.always)
    @implicit
    def __init__(out self: StaticString, lit: StringLiteral):
        """Construct a new `StringSpan` from a `StringLiteral`.

        Args:
            lit: The literal to construct this `StringSpan` from.
        """
        # Since a StaticString has static origin, it will outlive
        # whatever arbitrary `origin` the user has specified they need this
        # slice to live for.
        # SAFETY:
        #   StaticString is guaranteed to use UTF-8 encoding.
        # FIXME(MSTDL-160):
        #   Ensure StringLiteral _actually_ always uses UTF-8 encoding.
        self = StaticString(lit.value)

    # Ordinary StringSpan iteration also yields grapheme-cluster sub-views.
    def __iter__(self) -> GraphemeSliceIter[ImmOrigin(Self.origin)]:
        return GraphemeSliceIter[ImmOrigin(Self.origin)](self)

    # Numeric parsing through the free `atol`/`atof`, which take a `String`.
    def __int__(self) raises -> Int:
        return atol(String(self))

    def __float__(self) raises -> Float64:
        return atof(String(self))

    @inline(.always)
    def byte_length(self) -> Int:
        return self._size

    # `os.PathLike`: the viewed text names the path.
    def __fspath__(self) -> String:
        return String(self)

    def __bool__(self) -> Bool:
        return self._size > 0

    # Equality is bytewise against another view or an owned String (upstream's
    # `__eq__` overloads); the operator selects by the right operand's type.
    # The `Self` overload is `Equatable`'s witness.
    def __eq__(self, rhs_same: Self) -> Bool:
        return self.__eq__(rhs=rhs_same)

    def __eq__(self, rhs: StringSpan) -> Bool:
        if self._size != rhs._size:
            return False
        var i = 0
        while i < self._size:
            if Int(self._data[i]) != Int(rhs._data[i]):
                return False
            i += 1
        return True

    def __eq__(self, rhs: String) -> Bool:
        if self._size != rhs.byte_length():
            return False
        var i = 0
        while i < self._size:
            if Int(self._data[i]) != Int(rhs.unsafe_ptr()[i]):
                return False
            i += 1
        return True

    # Upstream declares `__ne__` for views only (no `String` overload).
    def __ne__(self, rhs_same: Self) -> Bool:
        return self.__ne__(rhs=rhs_same)

    @inline(.always)
    def __ne__(self, rhs: StringSpan) -> Bool:
        return not (self == rhs)

    # Bytewise over the overlapping content, then by length.
    @inline(.always)
    def __lt__(self, rhs: StringSpan) -> Bool:
        var len1 = self._size
        var len2 = rhs._size
        var shared = len1 if len1 < len2 else len2
        var i = 0
        while i < shared:
            if Int(self._data[i]) != Int(rhs._data[i]):
                return Int(self._data[i]) < Int(rhs._data[i])
            i += 1
        return len1 < len2

    @inline(.always)
    def __gt__(self, rhs: StringSpan) -> Bool:
        return not (self <= rhs)

    @inline(.always)
    def __le__(self, rhs: StringSpan) -> Bool:
        return not (rhs < self)

    @inline(.always)
    def __lt__(self, rhs: String) -> Bool:
        return self < StringSpan(rhs)

    @inline(.always)
    def __le__(self, rhs: String) -> Bool:
        return self <= StringSpan(rhs)

    @inline(.always)
    def __gt__(self, rhs: String) -> Bool:
        return self > StringSpan(rhs)

    @inline(.always)
    def __ge__(self, rhs: String) -> Bool:
        return StringSpan(rhs) <= self

    # Concatenates the viewed text `n` times; a non-positive count is empty.
    def __mul__(self, n: Int) -> String:
        var result = String()
        var i = 0
        while i < n:
            result._append_bytes_of(self, 0, self._size)
            i += 1
        return result^

    def __add__(self, rhs: StringSpan) -> String:
        return String._add(self.as_bytes(), rhs.as_bytes())

    def __radd__(self, lhs: StringSpan) -> String:
        return lhs + self

    def __contains__(self, substr: StringSpan) -> Bool:
        return Bool(self.find(substr))

    # Result APIs use byte offsets, like `len` and the byte-wise slice
    # (upstream `string_span.mojo`).  `find` and `rfind` give `None` for a
    # missing needle.  An empty needle matches at the search start for
    # `find` and at the byte length for `rfind`, unless `start` is past the
    # end; the affix tests are True for it.  A negative `start` counts from
    # the end and clamps.

    def find(self, substr: StringSpan, start: Int = 0) -> Optional[Int]:
        var start_byte = self._search_start(start)
        if substr._size == 0:
            if start_byte > self._size:
                return None
            return start_byte
        if self._size < substr._size + start:
            return None
        var at = self._find_from(substr, start_byte)
        if at < 0:
            return None
        return at

    def rfind(self, substr: StringSpan, start: Int = 0) -> Optional[Int]:
        if substr._size == 0:
            if start > self._size:
                return None
            return self._size
        if self._size < substr._size + start:
            return None
        var start_byte = self._search_start(start)
        var at = self._size - substr._size
        while at >= start_byte:
            if self._matches_at(substr, at):
                return at
            at -= 1
        return None

    def count(self, substr: StringSpan) -> Int:
        if substr._size == 0:
            return self._size + 1
        var total = 0
        var at = self._find_from(substr, 0)
        while at >= 0:
            total += 1
            at = self._find_from(substr, at + substr._size)
        return total

    # `start`/`end` are byte offsets; `end == -1` means the whole string. An
    # affix test asks about `start` itself, so it normalizes the offset the way
    # `find` does rather than comparing a found position with the raw argument:
    # a negative `start` counts from the end, and one past the byte length
    # matches nothing, not even the empty affix.
    def startswith(self, prefix: StringSpan, start: Int = 0, end: Int = -1) -> Bool:
        if end == -1:
            var at = self._search_start(start)
            if at + prefix._size > self._size:
                return False
            return self._matches_at(prefix, at)
        if start < 0 or end > self._size or end - start < prefix._size:
            return False
        return self._matches_at(prefix, start)

    def endswith(self, suffix: StringSpan, start: Int = 0, end: Int = -1) -> Bool:
        if suffix._size > self._size:
            return False
        if end == -1:
            if self._search_start(start) + suffix._size > self._size:
                return False
            return self._matches_at(suffix, self._size - suffix._size)
        if start < 0 or end > self._size or end - start < suffix._size:
            return False
        return self._matches_at(suffix, end - suffix._size)

    # Every occurrence of `old` replaced by `new`; an empty `old` interleaves
    # `new` before every codepoint.
    def replace(self, old: StringSpan, new: StringSpan) -> String:
        var result = String()
        if old._size == 0:
            var at = 0
            while at < self._size:
                var width = self._lead_width(Int(self._data[at]))
                result._append_bytes_of(new, 0, new._size)
                result._append_bytes_of(self, at, width)
                at += width
            return result^
        var start = 0
        var at = self._find_from(old, 0)
        while at >= 0:
            result._append_bytes_of(self, start, at - start)
            result._append_bytes_of(new, 0, new._size)
            start = at + old._size
            at = self._find_from(old, start)
        result._append_bytes_of(self, start, self._size - start)
        return result^

    # Eager owned pieces rather than current Mojo's borrowed views (the
    # recorded eager-result divergence), in upstream's four overloads.  An
    # empty separator yields an empty piece, every codepoint, and an empty
    # piece (upstream ignores `maxsplit` there); `maxsplit` bounds the number
    # of splits.
    @inline(.always)
    def split(self, sep: StringSpan) -> List[String]:
        return self._split_on(sep, -1)

    @inline(.always)
    def split(self, sep: StringSpan, maxsplit: Int) -> List[String]:
        return self._split_on(sep, maxsplit)

    # Whitespace split: runs of Python-space codepoints (POSIX space plus
    # U+0085, U+2028, U+2029) separate pieces and never yield empty ones.
    @inline(.always)
    def split(self, sep: NoneType = None) -> List[String]:
        return self._split_whitespace(-1)

    @inline(.always)
    def split(self, sep: NoneType = None, *, maxsplit: Int) -> List[String]:
        return self._split_whitespace(maxsplit)

    # Universal-newline line splitting (`\r\n` is one boundary; the set is
    # upstream's `\t\n\v\f\r\x1c\x1d\x1e\x85\u2028\u2029`); no
    # trailing empty line.
    def splitlines(self, keepends: Bool = False) -> List[String]:
        var lines = List[String]()
        var line_start = 0
        var at = 0
        while at < self._size:
            var width = self._newline_width_at(at)
            if width == 0:
                at += self._lead_width(Int(self._data[at]))
                continue
            var end = at + width if keepends else at
            lines.append(self._with_bytes(line_start, end - line_start))
            at += width
            line_start = at
        if line_start < self._size:
            lines.append(self._with_bytes(line_start, self._size - line_start))
        return lines^

    # Case conversion over the full Unicode 16 simple and SpecialCasing
    # tables (upstream `to_uppercase`/`to_lowercase`); the table views are
    # built once per call.
    def upper(self) -> String:
        var upper = _upper_table()
        var upper2 = _upper2_table()
        var upper3 = _upper3_table()
        var result = String()
        var at = 0
        while at < self._size:
            var width = self._width_at(at)
            var scalar = self._scalar_at(at, width)
            _append_uppercased(result, upper, upper2, upper3, self, at, width, scalar)
            at += width
        return result^

    def lower(self) -> String:
        var lower = _lower_table()
        var lower2 = _lower2_table()
        var result = String()
        var at = 0
        while at < self._size:
            var width = self._width_at(at)
            var scalar = self._scalar_at(at, width)
            _append_lowercased(result, lower, lower2, self, at, width, scalar)
            at += width
        return result^

    # Upstream's rule: at least one cased character, and none that changes
    # when converted to the asked case, so a titlecase digraph is neither.
    def isupper(self) -> Bool:
        return self._size > 0 and self._all_cased_as(True)

    def islower(self) -> Bool:
        return self._size > 0 and self._all_cased_as(False)

    # Non-empty and made only of Python-space codepoints. Upstream's
    # `single_character` fast-path parameter is not ported.
    def is_ascii_whitespace(self) -> Bool:
        var at = 0
        while at < self._size:
            var width = self._space_width_at(at)
            if width == 0:
                return False
            at += width
        return self._size > 0

    def is_ascii_digit(self) -> Bool:
        var i = 0
        while i < self._size:
            var b = Int(self._data[i])
            if b < 48 or b > 57:
                return False
            i += 1
        return self._size > 0

    def is_ascii_printable(self) -> Bool:
        var i = 0
        while i < self._size:
            var b = Int(self._data[i])
            if b < 32 or b > 126:
                return False
            i += 1
        return True

    # Byte-width justification with a one-byte fill character (upstream's
    # `ascii_*` family); a string at least `width` bytes long is returned
    # unchanged, and center puts the extra fill byte on the right.
    def ascii_rjust(self, width: Int, fillchar: StringSpan = " ") -> String:
        return self._justify(width - self._size, width, fillchar)

    def ascii_ljust(self, width: Int, fillchar: StringSpan = " ") -> String:
        return self._justify(0, width, fillchar)

    def ascii_center(self, width: Int, fillchar: StringSpan = " ") -> String:
        return self._justify((width - self._size) >> 1, width, fillchar)

    # The strip family and affix removal return sub-views of this buffer.
    # The default set is POSIX space (`" \t\n\v\f\r\x1c\x1d\x1e"`); the
    # `chars` form strips by codepoint membership in `chars`.
    @inline(.always)
    def strip(self) -> Self:
        var start = self._lstrip_bound(0, self._size)
        return self._sub_view(start, self._rstrip_bound(start, self._size))

    @inline(.always)
    def strip(self, chars: StringSpan) -> Self:
        var start = self._lstrip_chars_bound(chars, 0, self._size)
        return self._sub_view(start, self._rstrip_chars_bound(chars, start, self._size))

    @inline(.always)
    def lstrip(self) -> Self:
        return self._sub_view(self._lstrip_bound(0, self._size), self._size)

    @inline(.always)
    def lstrip(self, chars: StringSpan) -> Self:
        return self._sub_view(self._lstrip_chars_bound(chars, 0, self._size), self._size)

    @inline(.always)
    def rstrip(self) -> Self:
        return self._sub_view(0, self._rstrip_bound(0, self._size))

    @inline(.always)
    def rstrip(self, chars: StringSpan) -> Self:
        return self._sub_view(0, self._rstrip_chars_bound(chars, 0, self._size))

    def removeprefix(self, prefix: StringSpan, /) -> Self:
        if self.startswith(prefix):
            return self._sub_view(prefix._size, self._size)
        return self

    def removesuffix(self, suffix: StringSpan, /) -> Self:
        if suffix._size > 0 and self.endswith(suffix):
            return self._sub_view(0, self._size - suffix._size)
        return self

    def __hash__[H: Hasher](self, mut hasher: H):
        hasher._update_with_bytes(self.as_bytes())

    @inline(.always)
    def as_bytes(self) -> Span[Byte, Self.origin]:
        return Span[Byte, Self.origin](
            unsafe_ptr=self._data.unsafe_origin_cast[Self.origin](), length=self._size
        )

    @inline(.always)
    def codepoints(self) -> CodepointsIter[ImmOrigin(Self.origin)]:
        return CodepointsIter[ImmOrigin(Self.origin)](self)

    def codepoint_slices(self) -> CodepointSliceIter[ImmOrigin(Self.origin)]:
        return CodepointSliceIter[ImmOrigin(Self.origin)](self)

    def graphemes(self) -> GraphemeSliceIter[ImmOrigin(Self.origin)]:
        return GraphemeSliceIter[ImmOrigin(Self.origin)](self)

    def to_string(self) -> String:
        var result = String(unsafe_uninit_length=self._size)
        var dest = result.unsafe_ptr_mut()
        var i = 0
        while i < self._size:
            dest[i] = self._data[i]
            i += 1
        return result^

    @inline(.always)
    def __getitem__(self, *, byte: Int) raises -> Byte:
        if byte < 0:
            raise Error("StringSpan byte index out of range")
        if byte >= self._size:
            raise Error("StringSpan byte index out of range")
        return self._data[byte]

    def __getitem__(self, *, codepoint: Int) raises -> Codepoint:
        if codepoint < 0:
            raise Error("StringSpan codepoint index out of range")
        var index = 0
        var seen = 0
        while index < self._size:
            var width = self._width_at(index)
            if seen == codepoint:
                var text = self._with_bytes(index, width)
                return Codepoint(self._scalar_at(index, width), text: text^)
            seen += 1
            index += width
        raise Error("StringSpan codepoint index out of range")

    @inline(.always)
    def __getitem__(self, *, grapheme: Int) raises -> String:
        if grapheme < 0:
            raise Error("StringSpan grapheme index out of range")
        var index = 0
        var seen = 0
        while index < self._size:
            var end = self._next_grapheme_end(index)
            if seen == grapheme:
                return self._with_bytes(index, end - index)
            seen += 1
            index = end
        raise Error("StringSpan grapheme index out of range")

    # Non-raising counts (upstream): one codepoint per non-continuation
    # byte, and one extended grapheme cluster per forward scan step.
    def count_codepoints(self) -> Int:
        return self._codepoints_before(self._size)

    def count_graphemes(self) -> Int:
        return self._graphemes_between(0, self._size)

    def __reversed__(self) -> GraphemeSliceIter[ImmOrigin(Self.origin), False]:
        return GraphemeSliceIter[ImmOrigin(Self.origin), False](self)

    def codepoint_slices_reversed(
        self,
    ) -> CodepointSliceIter[ImmOrigin(Self.origin), False]:
        return CodepointSliceIter[ImmOrigin(Self.origin), False](self)

    def graphemes_reversed(self) -> GraphemeSliceIter[ImmOrigin(Self.origin), False]:
        return GraphemeSliceIter[ImmOrigin(Self.origin), False](self)

    def bytes(self) -> _BytesIter[Self.origin]:
        return _BytesIter(self, 0)

    # The immutable version of this view, keeping its provenance
    # (upstream's `Self.Immutable`).
    @inline(.always)
    def as_imm(self) -> Self.Immutable:
        return rebind[Self.Immutable](self)

    # The views before and after the `n`-th grapheme-cluster boundary
    # (`n == 0` yields `("", self)`, `n` past the end `(self, "")`), as
    # immutable views keeping this one's provenance.
    def split_at_grapheme(self, n: Int) -> Tuple[Self.Immutable, Self.Immutable]:
        if n < 0:
            abort("grapheme split index must be non-negative")
        var at = 0
        var seen = 0
        while seen < n and at < self._size:
            at = self._next_grapheme_end(at)
            seen += 1
        return (self._sub_view(0, at).as_imm(), self._sub_view(at, self._size).as_imm())

    @inline(.always)
    def __getitem__(self, *, byte: ContiguousSlice) -> Self:
        var start = byte.start.or_else(0)
        var end = byte.end.or_else(self._size)
        check_slice_bounds(start, end, self._size)
        if not self._boundary(start):
            abort("StringSpan byte slice endpoint is not a codepoint boundary")
        if not self._boundary(end):
            abort("StringSpan byte slice endpoint is not a codepoint boundary")
        return self._sub_view(start, end)

    @inline(.always)
    def __getitem__(self, *, codepoint: ContiguousSlice) -> Self:
        var total = self.count_codepoints()
        var start = codepoint.start.or_else(0)
        var end = codepoint.end.or_else(total)
        check_slice_bounds(start, end, total)
        return self._sub_view(self._codepoint_offset(start), self._codepoint_offset(end))

    @inline(.always)
    def __getitem__(self, *, grapheme: ContiguousSlice) -> Self:
        var total = self.count_graphemes()
        var start = grapheme.start.or_else(0)
        var end = grapheme.end.or_else(total)
        check_slice_bounds(start, end, total)
        return self._sub_view(self._grapheme_offset(start), self._grapheme_offset(end))

    def write_to(self, mut writer: Some[Writer]):
        writer.write_string(self)

    def write_repr_to(self, mut writer: Some[Writer]):
        self.to_string().write_repr_to(writer)

    @inline(.always)
    def format[*Ts: Writable](self, *args: *Ts) raises -> String:
        return _FormatUtils.format(self, *args)

    # A provenance-preserving sub-view over `[start, end)` of this buffer.
    def _sub_view(self, start: Int, end: Int) -> Self:
        var view = self
        view._data = view._data.unsafe_offset(start)
        view._size = end - start
        return view^

    # Whether `offset` falls between UTF-8 sequences (or at either end).
    def _boundary(self, offset: Int) -> Bool:
        if offset == 0 or offset == self._size:
            return True
        var b = Int(self._data[offset])
        if b < 128:
            return True
        return b >= 192

    def _split_on(self, sep: StringSpan, maxsplit: Int) -> List[String]:
        var parts = List[String]()
        if sep._size == 0:
            parts.append(String())
            var at = 0
            while at < self._size:
                var width = self._lead_width(Int(self._data[at]))
                parts.append(self._with_bytes(at, width))
                at += width
            parts.append(String())
            return parts^
        var start = 0
        var splits = 0
        var at = self._find_from(sep, 0) if maxsplit != 0 else -1
        while at >= 0:
            parts.append(self._with_bytes(start, at - start))
            start = at + sep._size
            splits += 1
            at = -1
            if maxsplit < 0 or splits < maxsplit:
                at = self._find_from(sep, start)
        parts.append(self._with_bytes(start, self._size - start))
        return parts^

    def _split_whitespace(self, maxsplit: Int) -> List[String]:
        var parts = List[String]()
        var at = 0
        var splits = 0
        while at < self._size:
            var width = self._space_width_at(at)
            if width > 0:
                at += width
                continue
            var end = at
            if maxsplit >= 0 and splits == maxsplit:
                end = self._size
            else:
                while end < self._size and self._space_width_at(end) == 0:
                    end += self._lead_width(Int(self._data[end]))
            parts.append(self._with_bytes(at, end - at))
            splits += 1
            at = end
        return parts^

    # Naive forward byte search from byte offset `start`: the offset of the
    # first match at or after it, or -1.
    def _find_from(self, sub: StringSpan, start: Int) -> Int:
        var at = start
        while at + sub._size <= self._size:
            if self._matches_at(sub, at):
                return at
            at += 1
        return -1

    # Whether `sub`'s bytes appear verbatim at byte offset `at`; the caller
    # keeps `at + sub._size` within the buffer.
    def _matches_at(self, sub: StringSpan, at: Int) -> Bool:
        var i = 0
        while i < sub._size:
            if Int(self._data[at + i]) != Int(sub._data[i]):
                return False
            i += 1
        return True

    # A negative search start counts from the end and clamps at 0.
    def _search_start(self, start: Int) -> Int:
        if start >= 0:
            return start
        var from_end = start + self._size
        return from_end if from_end > 0 else 0

    # An owned copy of bytes `[start, start + count)`.
    def _with_bytes(self, start: Int, count: Int) -> String:
        return self._sub_view(start, start + count).to_string()

    def _justify(self, start: Int, width: Int, fillchar: StringSpan) -> String:
        if self._size >= width:
            return self.to_string()
        assert fillchar.byte_length() == 1, "fill char needs to be a one byte literal"
        var result = String(capacity_bytes=width)
        var i = 0
        while i < start:
            result._append_bytes_of(fillchar, 0, 1)
            i += 1
        result._append_bytes_of(self, 0, self._size)
        while result.byte_length() < width:
            result._append_bytes_of(fillchar, 0, 1)
        return result^

    def _all_cased_as(self, upper: Bool) -> Bool:
        var lower_table = _lower_table()
        var lower2 = _lower2_table()
        var upper_table = _upper_table()
        var upper2 = _upper2_table()
        var upper3 = _upper3_table()
        var found = False
        var at = 0
        while at < self._size:
            var width = self._width_at(at)
            var scalar = self._scalar_at(at, width)
            at += width
            var has_lower = _has_lower_mapping(lower_table, lower2, scalar)
            var has_upper = _has_upper_mapping(upper_table, upper2, upper3, scalar)
            if has_upper if upper else has_lower:
                return False
            if has_lower if upper else has_upper:
                found = True
        return found

    def _codepoints_before(self, end: Int) -> Int:
        var count = 0
        var i = 0
        while i < end:
            if not self._is_continuation(Int(self._data[i])):
                count += 1
            i += 1
        return count

    def _graphemes_between(self, start: Int, end: Int) -> Int:
        var count = 0
        var at = start
        while at < end:
            at = self._next_grapheme_end(at)
            count += 1
        return count

    # The byte offset after `count` codepoints (strict: `count` must not
    # exceed the codepoint count).
    def _codepoint_offset(self, count: Int) -> Int:
        var index = 0
        var seen = 0
        while seen < count:
            if index >= self._size:
                abort("StringSpan codepoint slice bounds out of range")
            index += self._width_at(index)
            seen += 1
        return index

    # The byte offset after `count` extended grapheme clusters (strict).
    def _grapheme_offset(self, count: Int) -> Int:
        var index = 0
        var seen = 0
        while seen < count:
            if index >= self._size:
                abort("StringSpan grapheme slice bounds out of range")
            index = self._next_grapheme_end(index)
            seen += 1
        return index

    # The byte offset one past the extended grapheme cluster starting at
    # `start`: decode the first codepoint, then extend while the pair rules
    # join, tracking the run of consecutive regional indicators (class 7).
    def _next_grapheme_end(self, start: Int) -> Int:
        var index = start
        var width = self._width_at(index)
        var prev_class = self._grapheme_class(self._scalar_at(index, width))
        index += width
        var ri_run = 0
        if prev_class == 7:
            ri_run = 1
        while index < self._size:
            width = self._width_at(index)
            var next_class = self._grapheme_class(self._scalar_at(index, width))
            if not self._grapheme_joins(prev_class, next_class, ri_run):
                return index
            if next_class == 7:
                ri_run += 1
            else:
                ri_run = 0
            prev_class = next_class
            index += width
        return index

    # A boundary at or before `end` from which forward segmentation is
    # canonical: the start of the nearest preceding CR, LF, or Control
    # codepoint (a break always precedes one, GB5; a CR LF pair starts at
    # the CR, GB3), else the buffer start.
    def _safe_grapheme_start(self, end: Int) -> Int:
        var at = end
        while at > 0:
            var head = at - 1
            while head > 0 and self._is_continuation(Int(self._data[head])):
                head -= 1
            var cls = self._grapheme_class(self._scalar_at(head, self._width_at(head)))
            if cls == 2 and head > 0 and Int(self._data[head - 1]) == 13:
                return head - 1
            if cls == 1 or cls == 2 or cls == 3:
                return head
            at = head
        return 0

    # The start of the last extended grapheme cluster ending at `end`, found
    # by forward-scanning from `safe_start` (a `_safe_grapheme_start`).
    def _prev_grapheme_start(self, end: Int, safe_start: Int) -> Int:
        var at = safe_start
        var last = at
        while at < end:
            last = at
            at = self._next_grapheme_end(at)
        return last

    # Whether UAX #29 keeps `next_class` in the cluster after `prev_class`,
    # using the `_grapheme_class` codes.  `ri_run` is the count of consecutive
    # regional indicators ending at the previous codepoint.  GB11 is
    # simplified to "never break after ZWJ" (no Extended_Pictographic data);
    # GB9b (Prepend) is omitted.
    def _grapheme_joins(self, prev_class: Int, next_class: Int, ri_run: Int) -> Bool:
        # GB3: CR x LF.
        if prev_class == 1 and next_class == 2:
            return True
        # GB4/GB5: otherwise break around Control, CR, and LF.
        if prev_class == 3 or prev_class == 1 or prev_class == 2:
            return False
        if next_class == 3 or next_class == 1 or next_class == 2:
            return False
        # GB6: L x (L | V | LV | LVT).
        if prev_class == 8:
            if next_class == 8 or next_class == 9:
                return True
            if next_class == 11 or next_class == 12:
                return True
        # GB7: (LV | V) x (V | T).
        if prev_class == 11 or prev_class == 9:
            if next_class == 9 or next_class == 10:
                return True
        # GB8: (LVT | T) x T.
        if prev_class == 12 or prev_class == 10:
            if next_class == 10:
                return True
        # GB9/GB9a: x (Extend | ZWJ | SpacingMark).
        if next_class == 4 or next_class == 5 or next_class == 6:
            return True
        # GB11 simplified: ZWJ x anything.
        if prev_class == 5:
            return True
        # GB12/GB13: regional indicators join in pairs.
        if prev_class == 7 and next_class == 7:
            return ri_run % 2 == 1
        # GB999.
        return False

    # Grapheme_Cluster_Break class of `cp`: the documented essentials subset —
    # hand-maintained Control/Extend/SpacingMark ranges, regional indicators,
    # and fully arithmetic Hangul.  Class codes (comptime constants would echo
    # in the CLI's final-bindings listing, so the codes stay literal):
    #   0 Other, 1 CR, 2 LF, 3 Control, 4 Extend, 5 ZWJ, 6 SpacingMark,
    #   7 Regional_Indicator, 8 L, 9 V, 10 T, 11 LV, 12 LVT.
    # Unlisted codepoints are 0 (Other).
    def _grapheme_class(self, cp: Int) -> Int:
        if cp == 0x0D:
            return 1
        if cp == 0x0A:
            return 2
        # Control essentials (non-exhaustive): C0/C1, soft hyphen, zero-width
        # space, line/paragraph separators and directional formatting, word
        # joiner and invisible operators, byte-order mark.
        if cp < 0x20:
            return 3
        if cp >= 0x7F and cp <= 0x9F:
            return 3
        if cp == 0xAD or cp == 0x200B or cp == 0xFEFF:
            return 3
        if cp >= 0x2028 and cp <= 0x202E:
            return 3
        if cp >= 0x2060 and cp <= 0x2064:
            return 3
        if cp == 0x200D:
            return 5
        # Extend essentials (non-exhaustive): ZWNJ, combining-mark blocks for
        # Latin/Cyrillic/Hebrew/Arabic/Devanagari/Thai, combining diacritical
        # extensions/supplement, combining marks for symbols, variation
        # selectors (plus supplement), emoji skin-tone modifiers, and tags.
        if cp == 0x200C:
            return 4
        if cp >= 0x0300 and cp <= 0x036F:
            return 4
        if cp >= 0x0483 and cp <= 0x0489:
            return 4
        if cp >= 0x0591 and cp <= 0x05BD:
            return 4
        if cp == 0x05BF or cp == 0x05C7:
            return 4
        if cp >= 0x05C1 and cp <= 0x05C2:
            return 4
        if cp >= 0x05C4 and cp <= 0x05C5:
            return 4
        if cp >= 0x0610 and cp <= 0x061A:
            return 4
        if cp >= 0x064B and cp <= 0x065F:
            return 4
        if cp == 0x0670:
            return 4
        if cp >= 0x06D6 and cp <= 0x06DC:
            return 4
        if cp >= 0x0900 and cp <= 0x0902:
            return 4
        if cp == 0x093C or cp == 0x094D:
            return 4
        if cp >= 0x0941 and cp <= 0x0948:
            return 4
        if cp >= 0x0951 and cp <= 0x0957:
            return 4
        if cp == 0x0E31:
            return 4
        if cp >= 0x0E34 and cp <= 0x0E3A:
            return 4
        if cp >= 0x0E47 and cp <= 0x0E4E:
            return 4
        if cp >= 0x1AB0 and cp <= 0x1AFF:
            return 4
        if cp >= 0x1DC0 and cp <= 0x1DFF:
            return 4
        if cp >= 0x20D0 and cp <= 0x20FF:
            return 4
        if cp >= 0xFE00 and cp <= 0xFE0F:
            return 4
        if cp >= 0xFE20 and cp <= 0xFE2F:
            return 4
        if cp >= 0x1F3FB and cp <= 0x1F3FF:
            return 4
        if cp >= 0xE0020 and cp <= 0xE007F:
            return 4
        if cp >= 0xE0100 and cp <= 0xE01EF:
            return 4
        # SpacingMark essentials (non-exhaustive): Devanagari and Thai/Lao
        # spacing vowel signs.
        if cp == 0x0903 or cp == 0x093B:
            return 6
        if cp >= 0x093E and cp <= 0x0940:
            return 6
        if cp >= 0x0949 and cp <= 0x094C:
            return 6
        if cp >= 0x094E and cp <= 0x094F:
            return 6
        if cp == 0x0E33 or cp == 0x0EB3:
            return 6
        if cp >= 0x1F1E6 and cp <= 0x1F1FF:
            return 7
        # Hangul is fully arithmetic: conjoining jamo blocks and the
        # precomposed-syllable block, where LV syllables sit every 28 steps.
        if cp >= 0x1100 and cp <= 0x115F:
            return 8
        if cp >= 0xA960 and cp <= 0xA97C:
            return 8
        if cp >= 0x1160 and cp <= 0x11A7:
            return 9
        if cp >= 0xD7B0 and cp <= 0xD7C6:
            return 9
        if cp >= 0x11A8 and cp <= 0x11FF:
            return 10
        if cp >= 0xD7CB and cp <= 0xD7FB:
            return 10
        if cp >= 0xAC00 and cp <= 0xD7A3:
            if (cp - 0xAC00) % 28 == 0:
                return 11
            return 12
        return 0

    # Non-raising scalar decode of the `width`-byte sequence at `at`.
    def _scalar_at(self, at: Int, width: Int) -> Int:
        var lead = Int(self._data[at])
        if width == 1:
            return lead
        var value = lead % 32 if width == 2 else (lead % 16 if width == 3 else lead % 8)
        var i = 1
        while i < width:
            value = value * 64 + Int(self._data[at + i]) % 64
            i += 1
        return value

    # Non-raising UTF-8 lead-byte width (a stray continuation byte counts as
    # one so scans always advance).
    def _lead_width(self, lead: Int) -> Int:
        if lead < 224:
            return 1 if lead < 192 else 2
        return 3 if lead < 240 else 4

    # The width of the sequence at `at`, clamped to the buffer so a
    # truncated tail never reads past the end.
    def _width_at(self, at: Int) -> Int:
        var width = self._lead_width(Int(self._data[at]))
        if at + width > self._size:
            return self._size - at
        return width

    def _is_continuation(self, b: Int) -> Bool:
        return b >= 128 and b < 192

    def _is_posix_space_byte(self, b: Int) -> Bool:
        return b == 32 or (b >= 9 and b <= 13) or (b >= 28 and b <= 30)

    # The byte width of the Python-space codepoint at byte offset `at`, or 0.
    def _space_width_at(self, at: Int) -> Int:
        var b = Int(self._data[at])
        if self._is_posix_space_byte(b):
            return 1
        return self._unicode_separator_width_at(at)

    # The byte width of the line boundary at byte offset `at` (`\r\n` counts
    # as one), or 0.
    def _newline_width_at(self, at: Int) -> Int:
        var b = Int(self._data[at])
        if b == 13:
            if at + 1 < self._size and Int(self._data[at + 1]) == 10:
                return 2
            return 1
        if (b >= 9 and b <= 13) or (b >= 28 and b <= 30):
            return 1
        return self._unicode_separator_width_at(at)

    # U+0085 (C2 85), U+2028 (E2 80 A8), and U+2029 (E2 80 A9).
    def _unicode_separator_width_at(self, at: Int) -> Int:
        var b = Int(self._data[at])
        if b == 0xC2 and at + 1 < self._size and Int(self._data[at + 1]) == 0x85:
            return 2
        if b == 0xE2 and at + 2 < self._size and Int(self._data[at + 1]) == 0x80:
            var b2 = Int(self._data[at + 2])
            if b2 == 0xA8 or b2 == 0xA9:
                return 3
        return 0

    def _lstrip_bound(self, start: Int, end: Int) -> Int:
        var at = start
        while at < end and self._is_posix_space_byte(Int(self._data[at])):
            at += 1
        return at

    def _rstrip_bound(self, start: Int, end: Int) -> Int:
        var at = end
        while at > start and self._is_posix_space_byte(Int(self._data[at - 1])):
            at -= 1
        return at

    def _lstrip_chars_bound(self, chars: StringSpan, start: Int, end: Int) -> Int:
        var at = start
        while at < end:
            var width = self._lead_width(Int(self._data[at]))
            if not chars._has_sequence(self, at, width):
                break
            at += width
        return at

    def _rstrip_chars_bound(self, chars: StringSpan, start: Int, end: Int) -> Int:
        var at = end
        while at > start:
            var head = at - 1
            while head > start and self._is_continuation(Int(self._data[head])):
                head -= 1
            if not chars._has_sequence(self, head, at - head):
                break
            at = head
        return at

    # Whether the `width` bytes of `other` at `at` occur in this buffer.  In
    # valid UTF-8 a whole sequence matches only at a codepoint boundary, so
    # this is codepoint membership.
    def _has_sequence(self, other: StringSpan, at: Int, width: Int) -> Bool:
        var pos = 0
        while pos + width <= self._size:
            var i = 0
            while i < width and Int(self._data[pos + i]) == Int(other._data[at + i]):
                i += 1
            if i == width:
                return True
            pos += 1
        return False


# ===-----------------------------------------------------------------------===#
# Formatter
# ===-----------------------------------------------------------------------===#
# Upstream's `collections/string/format.mojo`, the body of `String.format` and
# `StringSpan.format`: the template is parsed into `_FormatCurlyEntry`s at run
# time, then the literal text between them is written and each replacement
# field picks its argument from the pack.

# The kinds of substitution field a `_FormatCurlyEntry` holds (upstream's
# `_FieldVariantType` alternatives).
comptime _MANUAL_INDEXING = 0
comptime _AUTOMATIC_INDEXING = 1
comptime _KWARGS_FIELD = 2
comptime _ESCAPED_BRACE = 3


@fieldwise_init
struct _PrecompiledEntriesRuntime[*Ts: Writable](Movable):
    var entries: List[_FormatCurlyEntry]
    var size_hint: Int


struct _FormatUtils:
    @staticmethod
    def format_precompiled[
        *Ts: Writable,
    ](
        mut writer: Some[Writer],
        format: StringSpan,
        compiled: _PrecompiledEntriesRuntime[*Ts],
        *args: *Ts,
    ):
        var offset = 0
        var fmt_len = format.byte_length()
        var auto_arg_index = 0
        for e in compiled.entries:
            writer.write(format[byte = offset : e.first_curly])
            e._format_entry[*Ts](writer, *args, auto_idx=auto_arg_index)
            offset = e.last_curly + 1
        writer.write(format[byte = offset : fmt_len])

    @staticmethod
    def format[*Ts: Writable](format: StringSpan, *args: *Ts) raises -> String:
        var buffer = String()
        Self.format_to_runtime(buffer, format, *args)
        return buffer^

    # Upstream's signature, but the template is parsed when the call runs:
    # the pin parses it at compile time and rejects a bad one there, where
    # this aborts with the same message.
    @staticmethod
    def format_to_comptime[
        format: StaticString,
        *Ts: Writable,
    ](mut writer: Some[Writer], *args: *Ts):
        try:
            Self.format_to_runtime(writer, format, *args)
        except e:
            abort(String(e))

    @staticmethod
    def format_to_runtime[
        *Ts: Writable,
    ](mut writer: Some[Writer], format: StringSpan, *args: *Ts) raises:
        var compiled = Self.compile_entries_runtime[*Ts](format)
        Self.format_precompiled(writer, format, compiled, *args)

    @staticmethod
    def compile_entries_runtime[
        *Ts: Writable
    ](format: StringSpan) raises -> _PrecompiledEntriesRuntime[*Ts]:
        var manual_indexing_count = 0
        var automatic_indexing_count = 0
        var raised_manual_index = Optional[Int](None)
        var raised_automatic_index = Optional[Int](None)
        var raised_kwarg_field = Optional[String](None)
        comptime n_args = Ts.length
        var r_curly = UInt8(125)
        var l_curly = UInt8(123)

        var entries = List[_FormatCurlyEntry]()
        var start = Optional[Int](None)
        var skip_next = False
        var fmt_bytes = format.as_bytes()
        var fmt_len = len(fmt_bytes)
        var total_estimated_entry_byte_width = 0

        var i = -1
        while i + 1 < fmt_len:
            i += 1
            if skip_next:
                skip_next = False
                continue
            if fmt_bytes[i] == l_curly:
                if not start:
                    start = i
                    continue
                if i - start.value() != 1:
                    raise Error("there is a single curly { left unclosed or unescaped")
                # python escapes double curlies
                entries.append(_FormatCurlyEntry(start.value(), i, _ESCAPED_BRACE, 0))
                start = None
                continue
            elif fmt_bytes[i] == r_curly:
                if not start:
                    # python escapes double curlies
                    if (i + 1) < fmt_len:
                        if fmt_bytes[i + 1] == r_curly:
                            entries.append(_FormatCurlyEntry(i, i + 1, _ESCAPED_BRACE, 1))
                            total_estimated_entry_byte_width += 2
                            skip_next = True
                            continue
                    raise Error("there is a single curly } left unclosed or unescaped")

                var start_value = start.value()
                var current_entry = _FormatCurlyEntry(start_value, i, _AUTOMATIC_INDEXING, 0)

                if i - start_value != 1:
                    if current_entry._handle_field_and_break(
                        format,
                        n_args,
                        i,
                        start_value,
                        automatic_indexing_count,
                        raised_automatic_index,
                        manual_indexing_count,
                        raised_manual_index,
                        raised_kwarg_field,
                        total_estimated_entry_byte_width,
                    ):
                        break
                else:  # automatic indexing
                    if automatic_indexing_count >= n_args:
                        raised_automatic_index = automatic_indexing_count
                        break
                    automatic_indexing_count += 1
                    total_estimated_entry_byte_width += 8  # guessing
                entries.append(current_entry)
                start = None

        if raised_automatic_index:
            raise Error("Automatic indexing require more args in *args")
        elif raised_kwarg_field:
            var val = raised_kwarg_field.value()
            raise Error("Index " + val + " not in kwargs")
        elif manual_indexing_count != 0 and automatic_indexing_count != 0:
            raise Error("Cannot both use manual and automatic indexing")
        elif raised_manual_index:
            var val = raised_manual_index.value()
            raise Error("Index " + String(val) + " not in *args")
        elif start:
            raise Error("there is a single curly { left unclosed or unescaped")
        return _PrecompiledEntriesRuntime[*Ts](entries^, total_estimated_entry_byte_width)


# The struct that handles string formatting by curly braces entries.
struct _FormatCurlyEntry(ImplicitlyCopyable):
    # The index of an opening brace around a substitution field.
    var first_curly: Int
    # The index of a closing brace around a substitution field.
    var last_curly: Int
    # The type of conversion for the entry: {ord("s"), ord("r")}, or 0.
    var conversion_flag: UInt8
    # The substitution field: its kind, and the manual index, or for an
    # escaped curly 0 for `{` and 1 for `}`.
    var field_kind: Int
    var field_value: Int

    def __init__(
        out self,
        first_curly: Int,
        last_curly: Int,
        field_kind: Int,
        field_value: Int,
        conversion_flag: UInt8 = 0,
    ):
        self.first_curly = first_curly
        self.last_curly = last_curly
        self.field_kind = field_kind
        self.field_value = field_value
        self.conversion_flag = conversion_flag

    @inline(.always)
    def is_escaped_brace(self) -> Bool:
        return self.field_kind == _ESCAPED_BRACE

    @inline(.always)
    def is_kwargs_field(self) -> Bool:
        return self.field_kind == _KWARGS_FIELD

    @inline(.always)
    def is_automatic_indexing(self) -> Bool:
        return self.field_kind == _AUTOMATIC_INDEXING

    @inline(.always)
    def is_manual_indexing(self) -> Bool:
        return self.field_kind == _MANUAL_INDEXING

    def _handle_field_and_break(
        mut self,
        fmt_src: StringSpan,
        len_pos_args: Int,
        i: Int,
        start_value: Int,
        mut automatic_indexing_count: Int,
        mut raised_automatic_index: Optional[Int],
        mut manual_indexing_count: Int,
        mut raised_manual_index: Optional[Int],
        mut raised_kwarg_field: Optional[String],
        mut total_estimated_entry_byte_width: Int,
    ) raises -> Bool:
        var field = fmt_src[byte = start_value + 1 : i]
        var field_bytes = field.as_bytes()
        var field_len = i - (start_value + 1)
        var exclamation_index = -1
        var idx = 0
        while idx < field_len:
            if field_bytes[idx] == UInt8(33):
                exclamation_index = idx
                break
            idx += 1
        var new_idx = exclamation_index + 1
        if exclamation_index != -1:
            if new_idx == field_len:
                raise Error("Empty conversion flag.")
            var conversion_flag = field_bytes[new_idx]
            var unrecognized = field_len - new_idx > 1
            if conversion_flag != UInt8(115):
                if conversion_flag != UInt8(114):
                    unrecognized = True
            if unrecognized:
                var f = field[byte = new_idx : field_len]
                raise Error("Conversion flag \"" + String(f) + "\" not recognized.")
            self.conversion_flag = conversion_flag
            field = field[byte = 0 : exclamation_index]
        else:
            new_idx += 1

        if field.byte_length() == 0:
            # an empty field, so it's automatic indexing
            if automatic_indexing_count >= len_pos_args:
                raised_automatic_index = automatic_indexing_count
                return True
            automatic_indexing_count += 1
        else:
            try:
                # field is a number for manual indexing:
                var number = atol(String(field))
                self.field_kind = _MANUAL_INDEXING
                self.field_value = number
                if number >= len_pos_args or number < 0:
                    raised_manual_index = number
                    return True
                manual_indexing_count += 1
            except e:
                # field is a keyword for **kwargs:
                self.field_kind = _KWARGS_FIELD
                raised_kwarg_field = Optional[String](String(field))
                return True
        return False

    def _format_entry[
        *Ts: Writable,
    ](self, mut writer: Some[Writer], *args: *Ts, mut auto_idx: Int):
        if self.is_escaped_brace():
            writer.write("}" if self.field_value == 1 else "{")
        elif self.is_manual_indexing():
            self._format(self.field_value, writer, *args)
        elif self.is_automatic_indexing():
            self._format(auto_idx, writer, *args)
            auto_idx += 1

    # Upstream's nested `_format` closure over `self`, `args`, and `writer`.
    def _format[*Ts: Writable](self, idx: Int, mut writer: Some[Writer], *args: *Ts):
        var r_value = UInt8(114)
        var s_value = UInt8(115)
        comptime for i in range(Ts.length):
            if i == idx:
                var flag = self.conversion_flag
                if flag == 0:
                    args[i].write_to(writer)
                elif flag == s_value:
                    args[i].write_to(writer)
                elif flag == r_value:
                    args[i].write_repr_to(writer)


# `bytes()`: the raw UTF-8 bytes of a borrowed view.
@fieldwise_init
struct _BytesIter[
    mut: Bool, //, origin: Origin[mut=mut]
](Copyable, ImplicitlyCopyable, Iterator, Movable, Sized):
    comptime Element = Byte

    var src: StringSpan[Self.origin]
    var index: Int

    def __iter__(self) -> Self:
        return self

    def __next__(mut self) raises StopIteration -> Byte:
        if self.index >= self.src.byte_length():
            raise StopIteration()
        var at = self.index
        self.index += 1
        return self.src._data[at]

    def __len__(self) -> Int:
        return self.src.byte_length() - self.index

    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        var n = self.__len__()
        return (n, {n})



# Upstream's `_unsafe_strlen` (`std/collections/string/string_span.mojo`).
def _unsafe_strlen(ptr: ImmPointer[Byte, _], max: Int = Int.max) -> Int:
    var offset = 0
    while offset < max and ptr[unsafe_offset=offset]:
        offset += 1
    return offset


# Upstream's `std/ffi/cstring.mojo`: `_validate_bytes` and `CStringSpan`,
# a view over a NUL-terminated `c_char` sequence (`const char*`), the
# argument C-string parameters take. They are declared here, beside
# `StringSpan`, so `String.as_c_string_span()` names the view without
# importing `std.ffi`, which imports this module and re-exports
# `CStringSpan` under upstream's path; `c_char` is spelled `Int8`.
# A span's pointer names the span's element interior, where upstream's names
# its origin, so the initializers from a span cast it back. `__eq__` and
# `__ne__` take `Self`, where upstream's also compare a view of another
# origin: the two overloads would share one overload key (R105).
# Omitted: the `UnsafeNicheable` conformance with `niche_count` (R942),
# and `as_unsafe_any_origin` (R2384).
@inline(.always)
def _validate_bytes(slice: Span[Byte, _]) raises:
    var length = Int(_unsafe_strlen(slice.unsafe_ptr(), Int(len(slice))))
    if length == len(slice) - 1:
        return
    elif length == 0 or length == len(slice):
        raise Error("CStringSpan is not nul-terminated")
    else:
        raise Error("CStringSpan has interior nul byte")


@__transparent_wrapper
struct CStringSpan[origin: ImmOrigin](
    Equatable,
    ImplicitlyCopyable,
    Sized,
    TrivialRegisterPassable,
    Writable,
):
    comptime _PointerType = Pointer[Int8, Self.origin]

    var _data: Self._PointerType

    @inline(.always)
    def __init__(
        out self,
        *,
        unsafe_from_ptr: Pointer[Int8, Self.origin],
    ):
        self._data = unsafe_from_ptr

    @inline(.always)
    def __init__(out self, span: StringSpan[Self.origin]) raises:
        _validate_bytes(span.as_bytes())
        self._data = (
            span.as_bytes()
            .unsafe_ptr()
            .unsafe_bitcast[Int8]()
            .unsafe_origin_cast[Self.origin]()
        )

    @inline(.always)
    def __init__(out self, span: Span[Byte, Self.origin]) raises:
        _validate_bytes(span)
        self._data = (
            span.unsafe_ptr()
            .unsafe_bitcast[Int8]()
            .unsafe_origin_cast[Self.origin]()
        )

    @inline(.always)
    def __eq__(self, rhs: Self) -> Bool:
        var a = self.ptr()
        var b = rhs.ptr()
        if a == b:
            return True

        while a[] == b[]:
            if a[] == Int8(0):
                return True
            a = a.unsafe_offset(1)
            b = b.unsafe_offset(1)
        return False

    @inline(.always)
    def __ne__(self, rhs: Self) -> Bool:
        return not (self == rhs)

    @inline(.always)
    def __len__(self) -> Int:
        return Int(_unsafe_strlen(self._data.unsafe_bitcast[Byte]()))

    def write_to(self, mut writer: Some[Writer]):
        writer.write_string(StringSpan(unsafe_from_utf8=self.as_bytes()))

    def write_repr_to(self, mut writer: Some[Writer]):
        t"CStringSpan({self.as_bytes_with_nul()})".write_to(writer)

    @inline(.always)
    def ptr(self) -> Pointer[Int8, Self.origin]:
        return self._data

    @inline(.always)
    def as_bytes(self) -> Span[Byte, Self.origin]:
        return Span[Byte, Self.origin](
            unsafe_ptr=self._data.unsafe_bitcast[Byte](),
            length=len(self),
        )

    @inline(.always)
    def as_bytes_with_nul(self) -> Span[Byte, Self.origin]:
        return Span[Byte, Self.origin](
            unsafe_ptr=self._data.unsafe_bitcast[Byte](),
            length=len(self) + 1,
        )
