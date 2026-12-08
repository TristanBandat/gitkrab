# Installation

## Linux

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

To open folders from the file manager with "Open With":

```sh
cp gitkrab.desktop ~/.local/share/applications/
```

## Windows

There is a [Chocolatey](https://chocolatey.org) package, which also installs git
if necessary. It is not in Chocolatey's public repository yet. Until then:

1. Open the latest successful run on the
   [Actions page](https://github.com/TristanBandat/gitkrab/actions/workflows/ci.yml).
   Downloading from there needs a GitHub account.
2. Download `gitkrab-chocolatey` and unpack it.
3. Run this in that folder, as administrator:

```powershell
choco install gitkrab --source ".;https://community.chocolatey.org/api/v2/"
```

### Without Chocolatey

Install [Git for Windows](https://git-scm.com/download/win), download
`gitkrab-windows-x64` from the same page, and keep all its files together.
Double-click `gitkrab.exe`, or drag a repository's folder onto it.

### Building it yourself

`windows/build.sh` builds the Windows program on Linux. It needs only podman, and
writes a zip file to `dist`.
