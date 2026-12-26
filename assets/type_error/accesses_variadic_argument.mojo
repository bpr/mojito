# expect: variadic arguments and packs cannot have refined access specifications
# A collector's elements are no one argument's storage.
def f(*xs: Int) __accesses(imm xs):
    pass


def main():
    pass
