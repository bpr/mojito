@always_inline("nodebug")
def may_raise(x: Int) raises -> Int:
    if x < 0:
        raise Error("negative")
    return x


@always_inline("nodebug")
def add_one(x: Int) -> Int:
    if x > 100:
        return x
    return x + 1


def region_in_try_region(x: Int):
    try:
        print(add_one(may_raise(x)))
    except:
        print("error")


def main():
    region_in_try_region(4)
    region_in_try_region(-4)
