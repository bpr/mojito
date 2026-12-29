# A nested function's clause names a local of the function around it.
def main():
    var x = 1

    def inner(ref[x] a: Int) -> ref[x] Int:
        return a

    inner(x) = 5
    print(x)
    print(inner(x) + 1)
