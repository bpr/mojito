# expect: cannot implicitly convert
# A view a `String` method returns carries the string's interior origin,
# which does not convert to the string's own origin.
def trimmed(ref s: String) -> StringSpan[origin_of(s)]:
    return s.rstrip()


def main():
    var s = String("ab  ")
    print(trimmed(s))
