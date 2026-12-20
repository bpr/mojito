@always_inline("nodebug")
def apply[f: def(Int) thin -> Int](x: Int) -> Int:
    return f(x)


def double(x: Int) -> Int:
    return x * 2


def generic_kept(x: Int) -> Int:
    return apply[double](x)


def main():
    print(generic_kept(4))
