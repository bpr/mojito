@always_inline
def under_bound[n: Int]() -> Int:
    var t = 1
    comptime for _ in range(n):
        pass
    return t + t + t


@always_inline
def over_bound[n: Int]() -> Int:
    var t = 1
    comptime for _ in range(n):
        pass
    return t + t + t + t


def caller() -> Int:
    return under_bound[4]() + over_bound[4]()


def main():
    print(caller())
