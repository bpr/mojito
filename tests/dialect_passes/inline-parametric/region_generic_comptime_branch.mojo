@always_inline("nodebug")
def pick[flag: Bool](x: Int) -> Int:
    comptime if flag:
        return x - 1
    else:
        return x + 1


def region_generic_comptime_branch(x: Int) -> Int:
    return pick[True](x)


def main():
    print(region_generic_comptime_branch(4))
