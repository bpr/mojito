# An augmented assignment's place and value bind their lambdas,
# comprehensions, and walruses as a plain assignment's do.
def main():
    var total = 0
    total += (lambda -> Int: 1)()
    print(total)
    var l = [1, 2, 3]
    total += [v + 1 for v in l][2]
    print(total)
    var i = 0
    l[(i := 1)] += [i * v for v in [5, 6]][1]
    print(l[1], i)
    var s = "a"
    s += "".join([v + "b" for v in ["c", "d"]])
    print(s)
