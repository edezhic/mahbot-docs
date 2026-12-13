#!/bin/sh
# Fetch the East Asian measuring program the Word layout data records, once, into a development
# location outside the repository. It never runs as part of a build or a test: the instrument refuses
# without the program rather than measuring a line in a face it did not name.
#
# Usage: ./fetch-cjk.sh
#
# The URL, size, digest and path come from `assets/docx-layout/sources.json`, the record's one home;
# the program is downloaded to a partial file, its size and digest checked, and only then put where
# the instrument reads it. A program already in place with the recorded digest is left alone; one with
# another digest refuses rather than being replaced.

set -eu

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
record="$here/../../assets/docx-layout/sources.json"

# The one program the record states a fetch for, as the object that holds it. The record is small
# JSON with one field per line, so no interpreter is needed to read it.
fetched=$(awk '
    /"fetch"[[:space:]]*:/ { found = NR }
    { line[NR] = $0 }
    END {
        if (!found) exit 1
        first = found
        while (first > 1 && line[first] !~ /^[[:space:]]*\{/) first--
        last = found
        while (last < NR && line[last] !~ /^[[:space:]]*\}/) last++
        for (at = first; at <= last; at++) print line[at]
    }
' "$record") || {
    printf 'refusing: %s states no program to fetch\n' "$record" >&2
    exit 1
}

# One field of that object, as a string.
field() {
    printf '%s\n' "$fetched" |
        sed -n "s/.*\"$1\"[[:space:]]*:[[:space:]]*\"\([^\"]*\)\".*/\1/p" | head -n 1
}

url=$(field fetch)
expected=$(field sha256)
recorded_path=$(field path)
expected_size=$(sed -n 's/.*"bytes"[[:space:]]*:[[:space:]]*\([0-9][0-9]*\).*/\1/p' <<EOF | head -n 1
$fetched
EOF
)
if [ -z "$url" ] || [ -z "$expected" ] || [ -z "$expected_size" ] || [ -z "$recorded_path" ]; then
    printf 'refusing: the record states no URL, digest, size or path for the fetched program\n' >&2
    exit 1
fi

case "$recorded_path" in
    "~/"*) target="$HOME/${recorded_path#"~/"}" ;;
    *) target="$recorded_path" ;;
esac

digest() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

size() {
    wc -c <"$1" | tr -d ' '
}

if [ -f "$target" ]; then
    actual=$(digest "$target")
    if [ "$actual" = "$expected" ]; then
        printf '%s\n' "$target"
        exit 0
    fi
    printf 'refusing: %s is %s, and the record states %s\n' "$target" "$actual" "$expected" >&2
    exit 1
fi

mkdir -p "$(dirname "$target")"
partial="$target.part"
trap 'rm -f "$partial"' EXIT
printf 'fetching %s\n' "$url" >&2
curl -fsSL --proto '=https' --max-time 600 --retry 3 -o "$partial" "$url"
if [ "$(size "$partial")" != "$expected_size" ]; then
    printf 'refusing: the download is %s bytes, and the record states %s\n' "$(size "$partial")" "$expected_size" >&2
    exit 1
fi
if [ "$(digest "$partial")" != "$expected" ]; then
    printf 'refusing: the download is %s, and the record states %s\n' "$(digest "$partial")" "$expected" >&2
    exit 1
fi
mv "$partial" "$target"
printf '%s\n' "$target"
