#!/bin/bash
# Builds dist/gitkrab-VERSION-linux-x64.tar.gz, and the .deb and .rpm packages if
# nFPM is installed. Needs Rust from rustup and the GTK 4 development files.
# Built on an old distribution, the program runs on newer ones.
set -euo pipefail
cd "$(dirname "$0")/.."

target=x86_64-unknown-linux-gnu
cargo build --release --locked --target $target

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name=gitkrab-$version-linux-x64
out=dist/$name
rm -rf "$out" "$out.tar.gz"
mkdir -p "$out"
cp target/$target/release/gitkrab io.github.gitkrab.desktop data/icons/io.github.gitkrab.svg \
    README.md LICENSE "$out/"
strip "$out/gitkrab"

# GTK comes from the system; the Rust libraries are part of the program.
licenses=$(python3 windows/licenses.py $target "$out/licenses/rust-libraries")
std_docs=$(rustc --print sysroot)/share/doc/rust
mkdir "$out/licenses/rust-standard-library"
cp -r "$std_docs/COPYRIGHT-library.html" "$std_docs/licenses" "$out/licenses/rust-standard-library/"

tar -C dist -czf "$out.tar.gz" "$name"

if command -v nfpm >/dev/null; then
    rm -f dist/*.deb dist/*.rpm
    # nFPM fills in ${...} only in some places, so do it here for all.
    VERSION=$version PACKAGE=$out LICENSE=$licenses python3 -c '
import os, sys
sys.stdout.write(os.path.expandvars(sys.stdin.read()))' <linux/nfpm.yaml >dist/nfpm.yaml
    for packager in deb rpm; do
        nfpm package --config dist/nfpm.yaml --packager $packager --target dist/
    done
else
    echo "nFPM is not installed, so there are no .deb and .rpm packages."
fi
ls -lh dist/*.tar.gz dist/*.deb dist/*.rpm 2>/dev/null || true
