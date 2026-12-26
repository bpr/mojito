# expect: use of invalidated interior reference 'l["element"]'
# A stored iterator from `iter(list)` advanced after the list grows.
def main() raises:
    var l: List[Int] = [1, 2]
    var it = iter(l)
    l.append(3)
    print(next(it))
