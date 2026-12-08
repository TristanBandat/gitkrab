#!/bin/bash
# Builds dist/gitkrab-VERSION-linux-x64.tar.gz. Needs Rust from rustup and the
# GTK 4 development files. Built on an old distribution, it runs on newer ones.
set -euo pipefail
cd "$(dirname "$0")/.."

target=x86_64-unknown-linux-gnu
cargo build --release --locked --target $target

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name=gitkrab-$version-linux-x64
out=dist/$name
rm -rf "$out" "$out.tar.gz"
mkdir -p "$out"
cp target/$target/release/gitkrab gitkrab.desktop README.md LICENSE "$out/"
strip "$out/gitkrab"

# GTK comes from the system; the Rust libraries are part of the program.
python3 windows/licenses.py $target "$out/licenses/rust-libraries"
std_docs=$(rustc --print sysroot)/share/doc/rust
mkdir "$out/licenses/rust-standard-library"
cp -r "$std_docs/COPYRIGHT-library.html" "$std_docs/licenses" "$out/licenses/rust-standard-library/"

tar -C dist -czf "$out.tar.gz" "$name"
du -sh "$out" "$out.tar.gz"
