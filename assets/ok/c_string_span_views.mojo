# Upstream's `CStringSpan` over `c_char` bytes: a literal's view and a
# String's (whose literal-built buffer already carries its NUL, so the String
# stays static), `strlen` through `external_call`, the byte views, equality,
# the raising span initializers, and `repr`.
from std.ffi import CStringSpan, c_size_t, external_call


def main():
    print(len("ab".as_c_string_span()))
    var s = String("hello")
    var p = Int(s.unsafe_ptr())
    var c = s.as_c_string_span()
    print(len(c), Int(s.unsafe_ptr()) == p, s.capacity_bytes())
    print(c, external_call["strlen", c_size_t](c))
    var c2 = s.as_c_string_span()
    print(c2 == c2, c2 != c2)
    print(len(c2.as_bytes()), len(c2.as_bytes_with_nul()))
    var t = String("abc")
    var bytes = t.as_c_string_span().as_bytes_with_nul()
    try:
        var d = CStringSpan(bytes)
        print("ok", d)
    except e:
        print(e)
    try:
        var d = CStringSpan(t.as_bytes())
        print("ok", d)
    except e:
        print(e)
    print(repr(c2))
