# An origin binder whose `mut=` names a parameter the caller binds
# explicitly is rejected: its implicit `_mlir_origin` binder is inferred
# ahead of `m`, so its type cannot depend on it.
# expect: inferred parameter of type 'LITOrigin[m]' cannot depend on non-inferred parameter 'm'
def f[m: Bool, o: Origin[mut=m]](x: Int):
    print(x)


def main():
    f[True, MutOrigin.external](1)
