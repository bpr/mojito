@always_inline("nodebug")
def either(c: Bool, ref a: Int, ref b: Int) -> ref[a, b] Int:
    if c:
        return a
    return b


def caller():
    var y = 1
    var w = 2
    either(True, y, w) += 10
    print(y, w)


def main():
    caller()
