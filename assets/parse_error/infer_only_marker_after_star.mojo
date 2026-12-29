# expect: cannot specify '//' marker after '*' marker in parameter list
def f[*, a: Int, //, b: Int]() -> Int:
    return a + b


def main():
    print(f[b=2]())
