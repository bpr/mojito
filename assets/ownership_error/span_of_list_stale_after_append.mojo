# expect: use of invalidated interior reference 'l["element"]'
# A `Span(list)` view used after the list grows, which may move its elements.
def main():
    var l: List[Int] = [1, 2, 3]
    var s = Span(l)
    l.append(4)
    print(len(s))
