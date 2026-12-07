# A runtime `guard` belongs in a function body.
# expect: 'guard' must be contained in a function
comptime N = 1
guard N > 0 else:
    pass


def main():
    print(N)
