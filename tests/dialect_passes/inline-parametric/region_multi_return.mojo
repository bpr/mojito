@always_inline("nodebug")
def clamp(x: Int, low: Int, high: Int) -> Int:
    if x < low:
        return low
    elif x > high:
        return high
    else:
        return x


def region_multi_return(x: Int) -> Int:
    var y = clamp(x, 0, 10)
    return y * 2


def main():
    print(region_multi_return(15), region_multi_return(-1), region_multi_return(4))
