# A `comptime guard` belongs in a function body.
# expect: 'comptime guard' must be contained in a function
comptime N = 3
comptime guard N > 0 else:
    pass


def main():
    print(N)
