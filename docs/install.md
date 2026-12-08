# Installation

All downloads are on the [releases page](https://github.com/TristanBandat/gitkrab/releases/latest).

## Linux

### Download

`gitkrab-VERSION-linux-x64.tar.gz` runs on Linux distributions from about 2024
on (glibc 2.39 and GTK 4.12 or newer), such as Ubuntu 24.04, Debian 13 and
Fedora 40. It needs git and GTK 4, which most desktops already have.

```sh
tar xzf gitkrab-*-linux-x64.tar.gz
mkdir -p ~/.local/bin
cp gitkrab-*-linux-x64/gitkrab ~/.local/bin/
```

### Building it yourself

You need git, [Rust](https://rustup.rs) 1.92 or newer, and the development files
of GTK 4.12 or newer.

On Fedora:

```sh
sudo dnf install gtk4-devel gcc
```

On Debian and Ubuntu:

```sh
sudo apt install libgtk-4-dev build-essential
```

Then:

```sh
git clone https://github.com/TristanBandat/gitkrab.git
cd gitkrab
cargo install --path .
```

### "Open With" in the file manager

`gitkrab.desktop` is in the download and in the repository:

```sh
cp gitkrab.desktop ~/.local/share/applications/
```

## Windows

There is a [Chocolatey](https://chocolatey.org) package, which also installs git
if necessary. It is not in Chocolatey's public repository yet. Until then:

1. Download `gitkrab.VERSION.nupkg` from the [releases page](https://github.com/TristanBandat/gitkrab/releases/latest) into an
   empty folder.
2. Run this in that folder, as administrator:

```powershell
choco install gitkrab --source ".;https://community.chocolatey.org/api/v2/"
```

### Without Chocolatey

Install [Git for Windows](https://git-scm.com/download/win), download
`gitkrab-VERSION-windows-x64.zip` and unpack it, keeping all its files together.
Double-click `gitkrab.exe`, or drag a repository's folder onto it.

### Building it yourself

`windows/build.sh` builds the Windows program on Linux. It needs only podman, and
writes a zip file to `dist`.

## Making a release

1. Set the new version in `Cargo.toml` and bring it into `main`, through `dev`
   as usual.
2. Tag the merge commit on `main` and push the tag:

```sh
git switch main && git pull
git tag v0.1.0
git push origin v0.1.0
```

CI then builds and tests everything and publishes the release with all three
packages.
