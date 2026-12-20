def scaled_by[k: Int](x: Int) -> Int:
    @always_inline("nodebug")
    def mul(y: Int) {} -> Int:
        return y * k

    return mul(x)


def main():
    print(scaled_by[3](4))
