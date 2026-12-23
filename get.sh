#!/bin/sh
# Install tsword from its latest release, with no Rust and nothing to
# build: Linux (x86_64) and Termux on Android (aarch64, armv7).
#
#   curl -fsSL https://raw.githubusercontent.com/giquo/tsword/main/get.sh | sh
#
# Options, after `sh -s --` when piped:
#   --prefix DIR   where to install (default: ~/.cargo if you have Rust,
#                  else ~/.local or where it already is; Termux: $PREFIX)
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
            say "Without --prefix, you end up with one tsword: another copy of yours is removed."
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
    default=${PREFIX:?}
elif [ "$os" = Linux ]; then
    case $arch in
        x86_64 | amd64) asset_arch=linux-x86_64 ;;
        *) die "no ready-made build for Linux on $arch. With Rust: cargo build --release" ;;
    esac
    default=${HOME:?}/.local
else
    die "no ready-made build for $os"
fi

# Without --prefix there's one copy of yours, always: it goes where that
# one belongs, and one found elsewhere is removed. With Rust that's
# cargo's folder, so `cargo install` and this write the same file. Not on
# Termux, where building takes so long that downloading is the norm.
cargo_home=${CARGO_HOME:-${HOME:?}/.cargo}
in_path() { case ":$PATH:" in *":$1:"*) return 0 ;; *) return 1 ;; esac }
one_copy=false
if [ -z "$prefix" ]; then
    one_copy=true
    if $termux; then
        prefix=$default
    elif command -v cargo >/dev/null 2>&1 && in_path "$cargo_home/bin"; then
        prefix=$cargo_home
    elif [ -x "$cargo_home/bin/tsword" ]; then
        prefix=$cargo_home
    else
        prefix=$default
    fi
fi

bin=$prefix/bin/tsword
# Cargo's folder has no share/ of its own.
if [ "$prefix" = "$cargo_home" ]; then
    doc=$HOME/.local/share/doc/tsword
else
    doc=$prefix/share/doc/tsword
fi

# The other copy of yours, if there is one: removed, or with --prefix,
# where you chose what goes where, only mentioned.
other_copies() {
    for other in "$cargo_home/bin/tsword" "$default/bin/tsword"; do
        [ "$other" != "$bin" ] && [ -x "$other" ] || continue
        if $one_copy; then
            rm -f "$other"
            say "Removed the other copy, $other (if your shell still looks there: hash -r)"
        else
            say "Note: there's another tsword at $other."
        fi
    done
}

if $uninstall; then
    rm -fv "$bin" "$doc/README.md" "$doc/LICENSE"
    rmdir "$doc" 2>/dev/null || true
    say "tsword uninstalled from $prefix."
    other_copies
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
other_copies
# cargo won't write over a file it didn't put there.
if [ "$prefix" = "$cargo_home" ] && ! grep -qs '^"tsword ' "$cargo_home/.crates.toml"; then
    say "Note: to build over this copy with cargo later, use: cargo install --force"
fi
say "Done. Run: tsword"
