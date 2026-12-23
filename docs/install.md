# Installation

All downloads are on the [releases page](https://github.com/TristanBandat/gitkrab/releases/latest).

## Linux

### Packages

The packages work on Linux distributions from about 2024 on (glibc 2.39 and
GTK 4.12 or newer). They also install git and GTK if necessary.

On Debian 13, Ubuntu 24.04 and newer, with `gitkrab_VERSION_amd64.deb`:

```sh
sudo apt install ./gitkrab_*_amd64.deb
```

On Fedora 40 and newer, with `gitkrab-VERSION.x86_64.rpm`:

```sh
sudo dnf install ./gitkrab-*.x86_64.rpm
```

### Without a package

`gitkrab-VERSION-linux-x64.tar.gz` contains the program alone. It needs git and
GTK 4.12 or newer, which most desktops already have.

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

This installs only the program. For its icon, see the next section.

### Icon and "Open With" in the file manager

The packages set this up. `cargo install` and copying the program alone don't, so
the dock shows a generic icon. To add both, run this in the repository:

```sh
install -Dm644 -t ~/.local/share/applications io.github.gitkrab.desktop
install -Dm644 -t ~/.local/share/icons/hicolor/scalable/apps data/icons/io.github.gitkrab.svg
update-desktop-database ~/.local/share/applications
gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor
```

In the folder unpacked from the download, the icon is `io.github.gitkrab.svg`,
without `data/icons/`.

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
   as usual. Label the pull request from `dev` to `main` with `Release`, so that
   it does not appear in the release notes.
2. Tag the merge commit on `main` and push the tag:

```sh
git switch main && git pull
git tag v0.4.1
git push origin v0.4.1
```

CI then builds and tests everything and publishes the release with all
packages. GitHub writes the release notes from the titles of the pull requests,
sorted by their labels (`enhancement`, `bug`, `documentation`); see
`.github/release.yml`. The .deb and .rpm packages are made with
[nFPM](https://nfpm.goreleaser.com); `linux/package.sh` makes them too if nFPM is
installed.
