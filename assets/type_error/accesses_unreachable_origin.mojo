# expect: access origin is not reachable through any argument
# No argument's type names `o`, so the function cannot reach it.
def f[o: MutOrigin](mut x: Int) __accesses(none o):
    pass


def main():
    pass
