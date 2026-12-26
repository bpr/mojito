# expect: use of invalidated interior reference 'l["element"]'
# A slice of `p[]` views the interior of the list `p` points to.
def main():
    var l: List[Int] = [1, 2]
    var p = Pointer(to=l)
    var s = p[][0:1]
    l.append(3)
    print(s[0])
