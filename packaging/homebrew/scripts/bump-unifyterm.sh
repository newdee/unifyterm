#!/usr/bin/env bash
# Point Formula/unifyterm.rb and Casks/unifyterm.rb at the latest published
# UnifyTerm release: the formula's three urls and the sha256 after each (the
# .tar.gz archives), the cask's version and its two sha256 (the .dmg images),
# from the .sha256 files the release publishes next to each.
# Prints "changed=true|false" (and the version) to $GITHUB_OUTPUT when set.
set -euo pipefail

formula="Formula/unifyterm.rb"
cask="Casks/unifyterm.rb"
tag=$(gh release view --repo newdee/unifyterm --json tagName --jq .tagName)
version="${tag#v}"
# The formula's version is the one in its urls (brew reads it from there).
current=$(sed -n 's|.*/releases/download/v\([^/]*\)/.*|\1|p' "$formula" | sort -u)
cask_current=$(sed -n 's|^ *version "\([^"]*\)".*|\1|p' "$cask")
out="${GITHUB_OUTPUT:-/dev/null}"

if [ "$(printf '%s\n' "$current" | wc -l)" -ne 1 ] || [ -z "$current" ]; then
  echo "expected one version in the formula's urls, found: $current" >&2
  exit 1
fi
if [ -z "$cask_current" ]; then
  echo "expected a version line in $cask" >&2
  exit 1
fi

tmp=$(mktemp -d)
sha() {
  gh release download "$tag" --repo newdee/unifyterm -p "$1.sha256" -D "$tmp" --clobber
  cut -d' ' -f1 "$tmp/$1.sha256"
}
changed=false

# The formula: each url moves to the new version; the sha256 that follows it is that archive's.
# The first release keeps its version but fills in the sha256s (placeholders of zeros before).
if [ "$version" != "$current" ] || grep -q 'sha256 "0\{64\}"' "$formula"; then
  arm=$(sha "unifyterm-${tag}-macos-aarch64.tar.gz")
  intel=$(sha "unifyterm-${tag}-macos-x86_64.tar.gz")
  linux=$(sha "unifyterm-${tag}-linux-x86_64.tar.gz")
  awk -v old="v${current}" -v new="v${version}" -v arm="$arm" -v intel="$intel" -v linux="$linux" '
    function swap(s,   i, r) {
      r = ""
      while ((i = index(s, old)) > 0) { r = r substr(s, 1, i - 1) new; s = substr(s, i + length(old)) }
      return r s
    }
    /url ".*-macos-aarch64\.tar\.gz"/ { want = arm }
    /url ".*-macos-x86_64\.tar\.gz"/ { want = intel }
    /url ".*-linux-x86_64\.tar\.gz"/ { want = linux }
    /^ *url "/ { $0 = swap($0); u++ }
    /^ *sha256 "/ && want != "" { sub(/"[0-9a-f]*"/, "\"" want "\""); want = ""; n++ }
    { print }
    END { if (u != 3 || n != 3) { print "expected 3 urls and 3 sha256 lines, found " u " and " n > "/dev/stderr"; exit 1 } }
  ' "$formula" > "$tmp/unifyterm.rb"
  mv "$tmp/unifyterm.rb" "$formula"
  echo "formula $current -> $version"
  changed=true
else
  echo "formula already at $current"
fi

# The cask: its version, and the sha256 of each disk image (arm: and intel:).
if [ "$version" != "$cask_current" ] || grep -q '"0\{64\}"' "$cask"; then
  arm=$(sha "unifyterm-${version}-macos-aarch64.dmg")
  intel=$(sha "unifyterm-${version}-macos-x86_64.dmg")
  awk -v version="$version" -v arm="$arm" -v intel="$intel" '
    /^ *version "/ { sub(/"[^"]*"/, "\"" version "\""); v++ }
    /arm: *"[0-9a-f]*"/ && /sha256/ { sub(/arm: *"[0-9a-f]*"/, "arm:   \"" arm "\""); a++ }
    /intel: *"[0-9a-f]*"/ { sub(/intel: *"[0-9a-f]*"/, "intel: \"" intel "\""); i++ }
    { print }
    END { if (v != 1 || a != 1 || i != 1) { print "expected one version, one arm: and one intel: sha256, found " v ", " a ", " i > "/dev/stderr"; exit 1 } }
  ' "$cask" > "$tmp/cask.rb"
  mv "$tmp/cask.rb" "$cask"
  echo "cask $cask_current -> $version"
  changed=true
else
  echo "cask already at $cask_current"
fi

echo "changed=$changed" >> "$out"
if [ "$changed" = true ]; then
  echo "version=$version" >> "$out"
fi
