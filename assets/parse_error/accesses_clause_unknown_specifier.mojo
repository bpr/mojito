# expect: expected 'none', 'imm', 'mut', or 'nested_origins' access specifier
def f(mut x: Int) __accesses(read x):
    pass


def main():
    pass
