# expect: use of invalidated interior reference 's["bytes"]'
# A `StringSpan(string)` view used after the string grows: the view carries
# the string's interior origin.
def main():
    var s = String("abc")
    var v = StringSpan(s)
    s += "d"
    print(v)
