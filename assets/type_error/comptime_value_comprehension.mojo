# expect: list comprehension must execute in runtime contexts
# A `comptime` value cannot be a comprehension, which runs its clauses.
def main():
    comptime squares = [i * i for i in range(3)]
    print(len(materialize[squares]()))
