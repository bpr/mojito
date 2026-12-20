def caller() -> Int:
    return ParameterList.of[1, 2]()[1]


def main():
    print(caller())
