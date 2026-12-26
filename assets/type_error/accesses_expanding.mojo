# expect: access specification may not expand the argument's default access
# A `read` argument is never written, so its clause may not declare `mut`.
def f(x: List[Int]) __accesses(mut x):
    pass


def main():
    pass
