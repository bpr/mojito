@always_inline("nodebug")
def clamp(x: Int, low: Int, high: Int) -> Int:
    if x < low:
        return low
    if x > high:
        return high
    return x


def region_multi_return(x: Int) -> Int:
    return clamp(x, 0, 10)


def main():
    print(region_multi_return(15), region_multi_return(-1), region_multi_return(4))
