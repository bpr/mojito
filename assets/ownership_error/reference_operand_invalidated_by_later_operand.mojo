# An operator loads its left operand once its right one is evaluated, so a
# reference the right one invalidates cannot be read there.
def grow(mut l: List[Int]) -> Int:
    l.append(1)
    return 1


def main():
    var l: List[Int] = [1, 2]
    ref r = l[1]
    print(r + grow(l))
