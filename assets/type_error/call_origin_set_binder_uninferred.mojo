# expect: failed to infer parameter 'o'
# An `OriginSet` binder no argument names fails to infer, named by its
# own name as upstream infers it as any other parameter.
def f[o: OriginSet](x: Int):
    print(x)


def main():
    f(1)
