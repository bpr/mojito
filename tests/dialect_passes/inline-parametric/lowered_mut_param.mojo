struct Counter:
    var n: Int

    def __init__(out self, n: Int):
        self.n = n


@always_inline("nodebug")
def bump(mut c: Counter):
    c.n += 1


def mut_param(mut c: Counter) -> Int:
    var d = Counter(c.n)
    bump(d)
    bump(c)
    return d.n


def main():
    var c = Counter(3)
    print(mut_param(c), c.n)
