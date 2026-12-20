@always_inline("nodebug")
def scale(x: Int, factor: Int = 2, offset: Int = 0) -> Int:
    return x * factor + offset


@always_inline("nodebug")
def mix(x: Float64 = 1.5, flag: Bool = True) -> Float64:
    if flag:
        return x
    return 0.0


def defaults(x: Int) -> Int:
    return scale(x)


def literal_defaults() -> Float64:
    return mix()


def main():
    print(defaults(5), literal_defaults())
