@always_inline("nodebug")
def scaled[k: Int](var x: Int) -> Int:
    x *= k
    return x


def generic_value(x: Int) -> Int:
    return scaled[3](x)


def main():
    print(generic_value(5))
