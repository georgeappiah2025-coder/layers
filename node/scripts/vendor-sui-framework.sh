#!/bin/sh
# vendor-sui-framework.sh - extract the Sui Move framework locally.
#
# Why: the Sui CLI normally resolves the framework with an implicit git
# clone, which hangs through this build VM's proxy. Move builds therefore
# use a locally extracted framework (see node/VM-INTEGRATION.md). This
# script makes that extraction repeatable and verified instead of manual.
#
# It extracts two packages from a Sui source tree, because the framework
# depends on its sibling:
#   <target>/sui-framework/   (Move.toml, sources/clock.move, ...)
#   <target>/move-stdlib/     (../move-stdlib, per sui-framework/Move.toml)
#
# Sources, exactly one of:
#   --tarball PATH   local Sui source tarball (e.g. sui-testnet-v1.86.1)
#   --url URL        download a tarball; REQUIRES --sha256, verified
#                    before anything is extracted. This script never
#                    downloads unverified code.
#   --from-dir DIR   copy from an already-extracted tree: a Sui repo root
#                    (crates/sui-framework/packages/...), a packages dir,
#                    or a dir already containing sui-framework/.
#
# Options:
#   --sha256 HEX     expected sha256 of the tarball (required with --url,
#                    optional but recommended with --tarball)
#   --target DIR     where to put sui-framework/ and move-stdlib/
#                    (default: $SUI_FRAMEWORK_TARGET, else
#                    ~/workspace/layers-spike-sui/framework)
#   --force          replace an existing vendored framework in --target
#   -h, --help       this text
#
# Environment equivalents: SUI_TARBALL, SUI_TARBALL_URL,
# SUI_TARBALL_SHA256, SUI_FRAMEWORK_TARGET.
#
# No secrets are read or needed. The vendored framework should match the
# Sui CLI in use (1.86.1) and, once chosen, the pinned git revision the
# node embeds (Day 9); see node/VM-INTEGRATION.md.

set -eu

prog=$(basename "$0")

usage() {
    sed -n '2,40p' "$0" | sed 's/^# \{0,1\}//'
}

die() {
    printf '%s: error: %s\n' "$prog" "$1" >&2
    exit 1
}

tarball=${SUI_TARBALL:-}
url=${SUI_TARBALL_URL:-}
from_dir=
sha256=${SUI_TARBALL_SHA256:-}
target=${SUI_FRAMEWORK_TARGET:-"$HOME/workspace/layers-spike-sui/framework"}
force=0

while [ $# -gt 0 ]; do
    case "$1" in
        --tarball) [ $# -ge 2 ] || die "--tarball needs a path"; tarball=$2; shift 2 ;;
        --url)     [ $# -ge 2 ] || die "--url needs a URL"; url=$2; shift 2 ;;
        --from-dir) [ $# -ge 2 ] || die "--from-dir needs a path"; from_dir=$2; shift 2 ;;
        --sha256)  [ $# -ge 2 ] || die "--sha256 needs a hex digest"; sha256=$2; shift 2 ;;
        --target)  [ $# -ge 2 ] || die "--target needs a path"; target=$2; shift 2 ;;
        --force)   force=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) die "unknown argument: $1 (try --help)" ;;
    esac
done

# Exactly one source.
sources=0
[ -n "$tarball" ] && sources=$((sources + 1))
[ -n "$url" ] && sources=$((sources + 1))
[ -n "$from_dir" ] && sources=$((sources + 1))
[ "$sources" -eq 1 ] || die "give exactly one of --tarball, --url or --from-dir (try --help)"

# Never download unverified code.
if [ -n "$url" ] && [ -z "$sha256" ]; then
    die "--url requires --sha256: refusing to download unverified code"
fi
if [ -n "$sha256" ]; then
    case "$sha256" in
        *[!0-9a-fA-F]*|'') die "--sha256 must be a hex digest" ;;
    esac
    [ "${#sha256}" -eq 64 ] || die "--sha256 must be 64 hex characters"
fi

# Target sanity: never operate on / or an empty path, and do not clobber
# an existing vendored framework unless told to.
[ -n "$target" ] || die "--target must not be empty"
[ "$target" != "/" ] || die "--target must not be /"
if [ -e "$target/sui-framework" ] && [ "$force" -ne 1 ]; then
    die "$target/sui-framework already exists; pass --force to replace it"
fi

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        die "no sha256sum or shasum available to verify the tarball"
    fi
}

verify_checksum() {
    # $1 = file. No-op when no expected digest was given (local tarball).
    [ -n "$sha256" ] || return 0
    actual=$(sha256_of "$1")
    # Compare case-insensitively by lowering both sides.
    expected_lc=$(printf '%s' "$sha256" | tr 'A-F' 'a-f')
    actual_lc=$(printf '%s' "$actual" | tr 'A-F' 'a-f')
    [ "$actual_lc" = "$expected_lc" ] ||
        die "sha256 mismatch for $1: expected $expected_lc, got $actual_lc"
    printf 'sha256 verified: %s\n' "$actual_lc"
}

tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/vendor-sui-framework.XXXXXX")
trap 'rm -rf "$tmpdir"' EXIT INT TERM

# Stage the two packages into $tmpdir/stage, then move into place, so a
# failed extraction never leaves a half-vendored framework in --target.
stage="$tmpdir/stage"
mkdir -p "$stage"

if [ -n "$from_dir" ]; then
    [ -d "$from_dir" ] || die "--from-dir is not a directory: $from_dir"
    if [ -d "$from_dir/crates/sui-framework/packages/sui-framework" ]; then
        packages="$from_dir/crates/sui-framework/packages"
    elif [ -d "$from_dir/sui-framework" ] && [ -d "$from_dir/move-stdlib" ]; then
        packages="$from_dir"
    else
        die "cannot find sui-framework + move-stdlib under $from_dir"
    fi
    cp -R "$packages/sui-framework" "$stage/sui-framework"
    cp -R "$packages/move-stdlib" "$stage/move-stdlib"
    printf 'copied framework packages from %s\n' "$packages"
else
    if [ -n "$url" ]; then
        tarball="$tmpdir/sui-src.tar.gz"
        printf 'downloading %s\n' "$url"
        if command -v curl >/dev/null 2>&1; then
            curl -fsSL -o "$tarball" "$url"
        elif command -v wget >/dev/null 2>&1; then
            wget -q -O "$tarball" "$url"
        else
            die "neither curl nor wget available to download the tarball"
        fi
    fi
    [ -f "$tarball" ] || die "tarball not found: $tarball"
    verify_checksum "$tarball"

    # Find the packages prefix inside the tarball, e.g.
    # sui-testnet-v1.86.1/crates/sui-framework/packages/
    listing="$tmpdir/listing.txt"
    tar -tf "$tarball" > "$listing"
    marker='crates/sui-framework/packages/sui-framework/Move.toml'
    entry=$(grep -E "(^|/)$marker\$" "$listing" | head -n 1 || true)
    [ -n "$entry" ] || die "tarball has no $marker; not a Sui source tarball?"
    prefix=${entry%"$marker"}          # e.g. sui-testnet-v1.86.1/
    packages="${prefix}crates/sui-framework/packages"
    # Components to strip so packages land directly in the stage dir.
    strip=$(printf '%s' "$packages" | awk -F/ '{print NF}')
    printf 'extracting %s/{sui-framework,move-stdlib} from %s\n' \
        "$packages" "$tarball"
    # Selective extraction: only the two packages, nothing else from the
    # monorepo tarball is written to disk.
    tar -xf "$tarball" -C "$stage" --strip-components="$strip" \
        "$packages/sui-framework" "$packages/move-stdlib"
fi

# Verify the expected layout before installing anything.
for required in \
    "sui-framework/Move.toml" \
    "sui-framework/sources/clock.move" \
    "sui-framework/sources/coin.move" \
    "move-stdlib/Move.toml"
do
    [ -f "$stage/$required" ] ||
        die "extracted framework is missing $required; refusing to install"
done
printf 'layout verified: sui-framework/Move.toml, sources/clock.move, sources/coin.move, move-stdlib/Move.toml\n'

# Install. With --force, remove only the two package dirs we own.
mkdir -p "$target"
if [ "$force" -eq 1 ]; then
    rm -rf "$target/sui-framework" "$target/move-stdlib"
fi
mv "$stage/sui-framework" "$target/sui-framework"
mv "$stage/move-stdlib" "$target/move-stdlib"

printf 'vendored Sui framework into %s\n' "$target"
printf 'Move.toml dependency line:\n'
printf 'Sui = { local = "%s/sui-framework" }\n' "$target"
printf '(adjust to a relative path from your package if you prefer)\n'
