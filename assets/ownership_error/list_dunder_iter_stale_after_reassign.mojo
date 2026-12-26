# expect: use of invalidated interior reference 'l["element"]'
# A stored iterator from `list.__iter__()` driven after the list is
# reassigned.
def main():
    var l: List[Int] = [1]
    var it = l.__iter__()
    l = [2]
    for x in it:
        print(x)
