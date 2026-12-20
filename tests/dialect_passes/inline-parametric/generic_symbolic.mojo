@always_inline("nodebug")
def scaled[k: Int](x: Int) -> Int:
    return x * k


def generic_symbolic[n: Int](x: Int) -> Int:
    return scaled[k = n + 1](x)


def main():
    print(generic_symbolic[2](5))
