# expect: invalidated interior reference
# Moving a view out of its variable does not end the generation the variable
# formed: a later reassignment over a grown list is used stale, as at the pin.


def main():
    var l: List[Int] = [1]
    var s = l[0:1]
    _ = s^
    l.append(2)
    s = l[0:2]
    print(s[1])
