# A `String(...)` initializer assigned straight back to the String its
# argument views.
def main():
    var s = String("abc  ")
    s = String(s.rstrip())
    print(s)
