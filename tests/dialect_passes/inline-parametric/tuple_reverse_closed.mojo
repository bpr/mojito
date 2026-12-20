def swapped(a: Int, b: Bool) -> Bool:
    var t = (a, b)
    var r = t^.reverse()
    return r[0]


def main():
    print(swapped(4, True))
