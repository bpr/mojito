# expect: use of invalidated interior reference 'l["element"]'
# A mutation through `p[]` is one of the storage `p` points to.
def main():
    var l: List[Int] = [1, 2]
    var p = Pointer(to=l)
    ref r = p[][1]
    p[].append(3)
    print(r)
