#!/bin/sh
# Install tsword from its latest release, with no Rust and nothing to
# build: Linux (x86_64) and Termux on Android (aarch64, armv7).
#
#   curl -fsSL https://raw.githubusercontent.com/giquo/tsword/main/get.sh | sh
#
# Options, after `sh -s --` when piped:
#   --prefix DIR   where to install (default ~/.local; Termux: $PREFIX)
#   --version X    a given release (0.0.4) instead of the latest
#   --uninstall    take it out again (same prefix)
#
# Your Bibles, settings and highlights are never touched.
set -eu

repo=giquo/tsword
prefix=
version=
uninstall=false

say() { printf '%s\n' "$*"; }
die() { printf 'get.sh: %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
    case $1 in
        --prefix) [ $# -ge 2 ] || die "--prefix needs a folder"; prefix=${2%/}; shift ;;
        --prefix=*) prefix=${1#--prefix=}; prefix=${prefix%/} ;;
        --version) [ $# -ge 2 ] || die "--version needs a number"; version=${2#v}; shift ;;
        --version=*) version=${1#--version=}; version=${version#v} ;;
        --uninstall) uninstall=true ;;
        -h | --help)
            say "Usage: get.sh [--prefix DIR] [--version X] [--uninstall]"
            say "Installs tsword from https://github.com/$repo/releases"
            exit 0 ;;
        *) die "unknown option: $1 (see --help)" ;;
    esac
    shift
done

# Where it runs, and so which release file it takes.
termux=false
if [ -n "${TERMUX_VERSION:-}" ] || case ${PREFIX:-} in *com.termux*) true ;; *) false ;; esac; then
    termux=true
fi
os=$(uname -s)
arch=$(uname -m)
if $termux; then
    # What Termux itself is built for, if dpkg can say: a 64-bit processor
    # may have a 32-bit Android, where uname still says aarch64.
    arch=$(dpkg --print-architecture 2>/dev/null) || arch=$(uname -m)
    case $arch in
        aarch64 | arm64) asset_arch=android-aarch64 ;;
        arm | armv7* | armv8l) asset_arch=android-armv7 ;;
        *) die "Termux on $arch: there are only aarch64 and armv7 builds" ;;
    esac
    [ -n "$prefix" ] || prefix=${PREFIX:?}
elif [ "$os" = Linux ]; then
    case $arch in
        x86_64 | amd64) asset_arch=linux-x86_64 ;;
        *) die "no ready-made build for Linux on $arch. With Rust: cargo build --release" ;;
    esac
    [ -n "$prefix" ] || prefix=${HOME:?}/.local
else
    die "no ready-made build for $os"
fi

bin=$prefix/bin/tsword
doc=$prefix/share/doc/tsword

if $uninstall; then
    rm -fv "$bin" "$doc/README.md" "$doc/LICENSE"
    rmdir "$doc" 2>/dev/null || true
    say "tsword uninstalled from $prefix."
    exit 0
fi

command -v curl >/dev/null 2>&1 || die "it needs curl (Termux: pkg install curl)"
command -v tar >/dev/null 2>&1 || die "it needs tar"
command -v sha256sum >/dev/null 2>&1 || die "it needs sha256sum, to check the download"

# The latest release's number, from where GitHub's "latest" link leads
# (no API, so no rate limit).
if [ -z "$version" ]; then
    url=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest") ||
        die "couldn't reach the releases of $repo"
    version=${url##*/v}
    case $version in
        [0-9]*) ;;
        *) die "couldn't tell the latest version (from $url)" ;;
    esac
fi

name=tsword-$version-$asset_arch
base=https://github.com/$repo/releases/download/v$version
tmp=$(mktemp -d)
trap 'rm -rf "${tmp:?}"' EXIT INT TERM

say "==> Downloading tsword $version ($asset_arch)"
curl -fL --progress-bar -o "$tmp/$name.tar.gz" "$base/$name.tar.gz" ||
    die "couldn't download $base/$name.tar.gz"
curl -fsSL -o "$tmp/SHA256SUMS" "$base/SHA256SUMS" ||
    die "couldn't download the checksums ($base/SHA256SUMS)"
want=$(awk -v f="$name.tar.gz" '$2 == f || $2 == "*" f { print $1 }' "$tmp/SHA256SUMS")
[ -n "$want" ] || die "$name.tar.gz isn't in SHA256SUMS"
[ "$(sha256sum "$tmp/$name.tar.gz" | cut -d' ' -f1)" = "$want" ] ||
    die "the download doesn't match its checksum; nothing was installed"

tar xzf "$tmp/$name.tar.gz" -C "$tmp"
src=$tmp/$name

say "==> Installing in $prefix"
mkdir -p "$prefix/bin" "$doc"
# Through a temporary name, so a running tsword isn't overwritten in place.
cp "$src/tsword" "$bin.new"
chmod 755 "$bin.new"
mv -f "$bin.new" "$bin"
cp "$src/README.md" "$src/LICENSE" "$doc/"
say "    $bin"

case ":$PATH:" in
    *":$prefix/bin:"*) ;;
    *) say "Note: $prefix/bin isn't on your PATH; add it to run tsword by name." ;;
esac
say "Done. Run: tsword"
