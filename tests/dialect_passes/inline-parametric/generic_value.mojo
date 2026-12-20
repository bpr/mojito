@always_inline("nodebug")
def scaled[k: Int](x: Int) -> Int:
    return x * k


def generic_value(x: Int) -> Int:
    return scaled[3](x)


def main():
    print(generic_value(5))
