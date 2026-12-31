# expect: '(expression temporary)' abandoned without being explicitly destroyed: unhandled explicitly destroyed type 'Boolable'
# `or` gives the operand it selects as a new value, which nothing consumes once
# the condition reads it.
def either[X: Boolable & ImplicitlyCopyable & Writable](a: X, b: X):
    if a or b:
        print(1)


def main():
    either(1, 0)
