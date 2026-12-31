# A loop over a span copies its elements into another list. The span's loan on
# its list ends with the loop, and the copies hold none.
def main():
    var xs: List[Int] = [1, 2, 3]
    var ys = List[Int]()
    var sp = Span(xs)
    for x in sp:
        ys.append(x)
    xs.append(9)
    print(len(xs), len(ys))
