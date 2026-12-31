# The iterator of a loop over a string's codepoint slices names the string's
# bytes, so growing the string in the loop makes the iterator stale.
# expect: use of invalidated interior reference
# requires: stdlib
def main():
    var s = String("abc")
    for c in s.codepoint_slices():
        print(c)
        s += "x"
