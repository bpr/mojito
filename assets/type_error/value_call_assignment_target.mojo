# expect: expression must be mutable in assignment
# A call returning a value is no assignment target.
def value(a: Int) -> Int:
    return a


def main():
    var k = 1
    value(k) = 9
    print(k)
