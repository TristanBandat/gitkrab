#!/bin/bash
# Builds dist/gitkrab-VERSION-windows-x64.zip on Linux. Needs only podman.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ "${1:-}" != --inside ]; then
    podman build -t gitkrab-windows windows
    exec podman run --rm --security-opt label=disable \
        -v "$PWD:/src" -v gitkrab-cargo:/root/.cargo -w /src \
        gitkrab-windows windows/build.sh --inside
fi

target=x86_64-pc-windows-gnu
sysroot=/usr/x86_64-w64-mingw32/sys-root/mingw
export CARGO_TARGET_DIR=target/windows
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_x86_64_pc_windows_gnu=x86_64-w64-mingw32-pkg-config
cargo build --release --locked --target $target
# The test programs too, to run them on Windows or in Wine. Cargo names
# them, but not the app it builds alongside, as test executables.
rm -rf dist/windows-tests
mkdir -p dist/windows-tests
cargo test --no-run --locked --target $target --message-format=json |
    python3 -c '
import json, sys
for line in sys.stdin:
    message = json.loads(line)
    if message.get("reason") == "compiler-artifact" and message["profile"]["test"]:
        print(message["executable"])' |
    xargs -I{} cp {} dist/windows-tests/

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name=gitkrab-$version-windows-x64
out=dist/$name
rm -rf "$out" "$out.zip"
mkdir -p "$out"
cp "$CARGO_TARGET_DIR/$target/release/gitkrab.exe" README.md LICENSE "$out/"

# Copy the DLLs that the program needs, then those that they need, and so on.
# What is not in the sysroot is part of Windows.
copy_dlls() {
    local dll
    for dll in $(x86_64-w64-mingw32-objdump -p "$1" | sed -n 's/.*DLL Name: //p'); do
        if [ -f "$sysroot/bin/$dll" ] && [ ! -f "$out/$dll" ]; then
            cp "$sysroot/bin/$dll" "$out/"
            copy_dlls "$out/$dll"
        fi
    done
}
copy_dlls "$out/gitkrab.exe"
x86_64-w64-mingw32-strip --strip-unneeded "$out"/*.dll

# GTK looks for these next to its DLLs.
mkdir -p "$out/share/glib-2.0/schemas" "$out/share/icons"
cp "$sysroot"/share/glib-2.0/schemas/org.gtk.gtk4.*.xml "$out/share/glib-2.0/schemas/"
glib-compile-schemas "$out/share/glib-2.0/schemas"
cp -r "$sysroot/share/icons/Adwaita" "$out/share/icons/"

# The licenses of everything copied above.
packages=$(for dll in "$out"/*.dll; do
    rpm -qf --qf '%{NAME}\n' "$sysroot/bin/$(basename "$dll")"
done | sort -u)
mkdir "$out/licenses"
for package in $packages mingw64-adwaita-icon-theme; do
    mkdir "$out/licenses/$package"
    rpm -q --qf 'Version: %{VERSION}-%{RELEASE}\nLicense: %{LICENSE}\nSource: %{SOURCERPM} (Fedora), %{URL}\n' \
        "$package" > "$out/licenses/$package/INFO.txt"
    rpm -q --licensefiles "$package" | while read -r file; do
        if [ -f "$file" ]; then cp "$file" "$out/licenses/$package/"; fi
    done
done

python3 windows/licenses.py $target "$out/licenses/rust-libraries"
# Rust's standard library is part of the program as well.
mkdir "$out/licenses/rust-standard-library"
cp /usr/share/licenses/rust/{COPYRIGHT,LICENSE-APACHE,LICENSE-MIT} \
    /usr/share/licenses/rust-std-static-x86_64-pc-windows-gnu/cargo-vendor.txt \
    "$out/licenses/rust-standard-library/"

(cd dist && zip -qr "$name.zip" "$name")
du -sh "$out" "$out.zip"
