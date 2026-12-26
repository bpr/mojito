# Question: is a piece of `s.split(" ")` still readable after `s` grows?
# Upstream (`1.4.0.dev2026122505`) rejects it: "use of invalidated interior
# reference 's["bytes"]'". Its `split` returns views at
# `origin_of(self)._get_owned_interior["bytes"]`, so `parts[0]` still
# borrows `s`'s bytes.
#
# Mojito runs it and prints `a`: its `String.split` returns `List[String]`,
# owned copies that borrow nothing.
#
# On the fix: move this file to
# `assets/ownership_error/split_piece_read_after_growth.mojo` with its
# `conformance/assets-mojo-errors.tsv` row, and delete the
# `split-returns-owned-strings` ledger row in docs/roadmap.md.
def main():
    var s = String("a b")
    var parts = s.split(" ")
    s += "x"
    print(parts[0])
