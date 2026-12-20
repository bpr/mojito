@always_inline("nodebug")
def scale(x: Int, factor: Int, offset: Int) -> Int:
    return x * factor + offset


def keywords(x: Int) -> Int:
    return scale(x, offset=1, factor=3)


def main():
    print(keywords(5))
