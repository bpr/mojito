# A `comptime guard`'s `else` block must not fall through, judged on the
# source whichever arm an instance selects: this one selects the
# continuation.
# expect: guard 'else' block must not fall through
def g[n: Int]() -> Int:
    comptime guard n > 0 else:
        pass
    return n


def main():
    print(g[1]())
