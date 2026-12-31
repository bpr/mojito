# A copy of a list's element holds no loan on the list: the first list grows or
# empties while the second, which took the copy, is still read.
def main():
    var a: List[Int] = [1, 2]
    var b = List[Int]()
    b.append(a[0])
    a.append(3)
    print(len(b), b[0], len(a))

    var names: List[String] = ["x", "y"]
    var kept = List[String]()
    kept.append(names[0])
    names.clear()
    print(len(kept), kept[0], len(names))
