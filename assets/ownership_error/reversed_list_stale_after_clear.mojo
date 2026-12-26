# expect: use of invalidated interior reference 'l["element"]'
# A stored iterator from `reversed(list)` driven after the list is cleared.
def main():
    var l: List[Int] = [1]
    var it = reversed(l)
    l.clear()
    for x in it:
        print(x)
