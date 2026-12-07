# expect: use of invalidated interior reference 's["bytes"]'
# `as_c_string_span()` views the string's `s["bytes"]` interior through an
# immutable cast (`ImmOrigin(...)`), which keeps the interior: an append
# stales the view.
def main():
    var s = String("hello")
    var c = s.as_c_string_span()
    s += "x"
    print(c)
