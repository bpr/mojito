# A view moved out of its variable and reassigned after its list grew
# holds only the fresh view, so its use is not stale: the pin prints `2`.


def main():
    var l: List[Int] = [1]
    var s = l[0:1]
    _ = s^
    l.append(2)
    s = l[0:2]
    print(s[1])
