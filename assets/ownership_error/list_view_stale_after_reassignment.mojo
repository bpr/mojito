# expect: invalidated interior reference
# A `var`'s view forms its interior generation at its first initialization,
# so reassigning it after the list grows stores into the stale generation's
# type and its next use is rejected, as at the pin.


def main():
    var l: List[Int] = [1]
    var s = l[0:1]
    l.append(2)
    s = l[0:2]
    print(s[1])
