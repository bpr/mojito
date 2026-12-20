@always_inline("nodebug")
def tri[n: Int]() -> Int:
    var total = 0
    comptime for i in range(n):
        total += i
    return total


def comptime_for_twice() -> Int:
    return tri[2]() + tri[3]()


def main():
    print(comptime_for_twice())
