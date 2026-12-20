@always_inline("nodebug")
def add_one(x: Int) -> Int:
    return x + 1


def closed_call(x: Int) -> Int:
    return add_one(x) * 2


def main():
    print(closed_call(3))
