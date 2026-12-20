@fieldwise_init
struct Box(Copyable):
    var v: Int

    @always_inline("nodebug")
    def take(deinit self) -> Int:
        return self.v


def taken(v: Int) -> Int:
    var b = Box(v)
    var t = b.copy().take()
    return t + b.v


def main():
    print(taken(4))
