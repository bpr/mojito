# Reassigning a view after its list grows replaces the stale view before
# any use: the variable holds the fresh view's interior generation, not
# the one its first initialization formed, so the pin prints `2`.


def main():
    var l: List[Int] = [1]
    var s = l[0:1]
    l.append(2)
    s = l[0:2]
    print(s[1])
