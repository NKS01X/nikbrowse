#!/usr/bin/env bash
set -euo pipefail

repo=NKS01X/rustbrowser
version="${1:-}"
if [[ -z "$version" ]]; then
  version="$(gh release view --repo "$repo" --json tagName --jq .tagName)"
fi
version="${version#v}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([~+.-][a-zA-Z0-9.+~-]+)?$ ]]
package="rustbrowser_${version}_amd64.deb"
stage="$(mktemp -d)"
trap 'rm -rf -- "$stage"' EXIT

gh release download "v$version" --repo "$repo" --dir "$stage" --pattern "$package" --pattern SHA256SUMS.txt
cd "$stage"
expected="$(awk -v file="$package" '$2 == file && $1 ~ /^[0-9a-fA-F]+$/ && length($1) == 64 { print $1 }' SHA256SUMS.txt)"
test "${#expected}" -eq 64
printf '%s  %s\n' "$expected" "$package" | sha256sum --check --strict
test "$(dpkg-deb -f "$package" Package)" = rustbrowser
test "$(dpkg-deb -f "$package" Version)" = "$version"

sudo apt-get install "./$package"
