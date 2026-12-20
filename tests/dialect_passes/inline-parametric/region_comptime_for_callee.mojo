@always_inline("nodebug")
def tri[n: Int]() -> Int:
    var total = 0
    comptime for i in range(n):
        total += i
    return total


def region_comptime_for_callee() -> Int:
    return tri[4]()


def main():
    print(region_comptime_for_callee())
