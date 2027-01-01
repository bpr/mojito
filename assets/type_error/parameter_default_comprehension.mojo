# expect: list comprehension must execute in runtime contexts
# A parameter's default is a compile-time value, so it cannot be a
# comprehension, which runs its clauses.
def count(values: List[Int] = [i for i in range(3)]):
    print(len(values))


def main():
    count()
