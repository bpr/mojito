# expect: 'f' parameter 'os' has 'OriginSet' type, but value has type 'MutOrigin'
# An `Origin` value is no origin set: supplied for an `OriginSet` binder,
# its type mismatches the binder's.
def f[os: OriginSet]():
    pass


def main():
    var x = 1
    f[origin_of(x)]()
