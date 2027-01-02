# An assignment forms its target first, so the reference `l[0]` returns is held
# while the value is evaluated, and `grown` ends it.
def grown(mut l: List[Int]) -> Int:
    l.append(3)
    return 7


def main():
    var l: List[Int] = [1, 2]
    l[0] = grown(l)
    print(l[0])
