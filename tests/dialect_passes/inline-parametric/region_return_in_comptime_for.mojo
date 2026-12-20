@always_inline("nodebug")
def find[n: Int](x: Int) -> Int:
    comptime for i in range(n):
        if x == i:
            return i
    return -1


def region_return_in_comptime_for(x: Int) -> Int:
    return find[3](x)


def main():
    print(region_return_in_comptime_for(1), region_return_in_comptime_for(5))
