# A call whose argument is a named view of `s`, assigned straight back to
# `s`: the result is built in a temporary, and `s`'s old value outlives the
# call that reads it.
def main():
    var s = String("abc  ")
    var r = s.rstrip()
    s = String(r)
    print(s)
