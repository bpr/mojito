# expect: 'f' parameter 'os' has 'OriginSet' type, but value has type 'ImmOrigin'
# An `Origin` binder is no origin set: forwarded to an `OriginSet` binder,
# its type mismatches the binder's, where a raw origin or a set converts.
def f[os: OriginSet]():
    pass


def g[o: ImmOrigin]():
    f[o]()


def main():
    var x = 1
    g[origin_of(x)]()
