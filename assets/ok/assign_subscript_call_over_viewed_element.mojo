# A nominal `__setitem__` store whose value is a call borrowing the bytes of
# the element it replaces.
def keep(v: StringSpan) -> String:
    return String(v)

def main():
    var xs: List[String] = [String("ab  "), String("c ")]
    xs[0] = keep(xs[0].rstrip())
    print(xs[0])
