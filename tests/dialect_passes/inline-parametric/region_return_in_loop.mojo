@always_inline("nodebug")
def search(n: Int) -> Int:
    var i = 0
    while i < n:
        if i * i > n:
            return i
        i += 1
    return n


def region_return_in_loop(n: Int) -> Int:
    var total = 0
    for k in range(n):
        total += search(k)
    return total


def main():
    print(region_return_in_loop(10))
