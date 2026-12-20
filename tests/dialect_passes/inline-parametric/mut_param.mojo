@always_inline("nodebug")
def bump(mut x: Int):
    x = x + 1


def mut_param(mut y: Int) -> Int:
    var z = y
    bump(z)
    bump(y)
    return z


def main():
    var y = 3
    print(mut_param(y), y)
