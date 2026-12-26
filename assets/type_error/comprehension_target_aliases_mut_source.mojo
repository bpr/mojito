# expect: aliasing values passed mutably to 'd' argument and passed immutably to 'key' argument in 'grow' call
# A comprehension target borrows its source's element, so passing it beside
# the source to a `mut` parameter is an aliasing error.
def grow(mut d: Dict[String, Int], key: String) -> Int:
    d[key] = 9
    return len(d)


def main():
    var d = {"a": 1, "b": 2}
    var sizes = [grow(d, k) for k in d]
    print(sizes[0])
