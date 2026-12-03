# `input()` on both backends: the prompt writes to stdout without a newline
# before the library body reads one stdin line (trailing newline stripped),
# and exhausted stdin does not block. Upstream's `input` raises `EOF` there,
# so the reads go through a helper that catches it and prints an empty tail.
# The parity harness pipes the same bytes to the native executable's stdin
# and to the VM's test-only input override, which captures prompts in the
# compared output.
def read_line(prompt: String) -> String:
    try:
        return input(prompt)
    except e:
        return String("")

def main():
    var first = read_line(String("first: "))
    var second = read_line(String("second: "))
    print("got", first)
    print("tail", second, "end")
