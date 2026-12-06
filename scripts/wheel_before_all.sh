#!/bin/sh
# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0

# Prepares one of cibuildwheel's manylinux or musllinux containers to build
# the wheel's library: Rust through rustup, and cargo-c's static binaries
# (building cargo-c would need OpenSSL headers, which the images lack).
# The release workflow runs it as CIBW_BEFORE_ALL_LINUX.

set -eu

CARGO_C_VERSION=0.10.28
arch=$(uname -m)
case "$arch" in
    x86_64) sum=debde8114216946e3f48cd8ec0c92e79734ec728baacd73e99d2889b56f18b3b ;;
    aarch64) sum=8a04c74e5e430a8d508142cdbe6174583b9f268f16904484484d75bbffcb01c0 ;;
    *) echo "no cargo-c binaries for $arch" >&2; exit 1 ;;
esac

curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
archive=$(mktemp)
curl -sSfL -o "$archive" "https://github.com/lu-zero/cargo-c/releases/download/v$CARGO_C_VERSION/cargo-c-$arch-unknown-linux-musl.tar.gz"
echo "$sum  $archive" | sha256sum -c -
tar xzf "$archive" -C "$HOME/.cargo/bin"
rm -f "$archive"
