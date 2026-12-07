def g(var s: String):
    print(s)
def g(var s: Int):
    print(s)
def f(s: String):
    g(s^)
def main():
    f(String("a"))
