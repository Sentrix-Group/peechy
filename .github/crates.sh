#!/bin/bash
# Fails when peechy needs more crates of others than this. Raise a number only
# on purpose, and then also in the two READMEs.
bad=0
while read -r system target most; do
  tree=$(cargo tree --locked -e normal,build --prefix none --target "$target") || exit 1
  n=$(sed 's/ (\*)$//; s/ (proc-macro)$//' <<<"$tree" | sort -u | grep -vc '^peechy ')
  echo "$system: $n crates, at most $most"
  [ "$n" -le "$most" ] || bad=1
done <<'LIST'
Linux x86_64-unknown-linux-gnu 201
Windows x86_64-pc-windows-msvc 101
macOS aarch64-apple-darwin 104
LIST
exit $bad
