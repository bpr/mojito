# expect: list comprehension must execute in runtime contexts
# An argument of a compile-time call cannot be a comprehension, which runs its
# clauses.
def main():
    comptime n = len([i for i in range(3)])
    print(n)
