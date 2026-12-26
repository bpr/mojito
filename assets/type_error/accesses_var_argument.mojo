# expect: 'var' arguments are always mutable and cannot have refined access specifications
# A `var` argument is the callee's own value, which nothing restricts.
def f(var x: List[Int]) __accesses(imm x):
    pass


def main():
    pass
