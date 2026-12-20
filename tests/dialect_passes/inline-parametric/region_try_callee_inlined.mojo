@always_inline("nodebug")
def guarded(x: Int) -> Int:
    try:
        if x < 0:
            raise Error("negative")
        return x
    except:
        return 0


def region_try_callee_inlined(x: Int) -> Int:
    return guarded(x)


def main():
    print(region_try_callee_inlined(4), region_try_callee_inlined(-4))
