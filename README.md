# gitkrab

Like `gitk --all`, but it refreshes itself. Commits, branch switches, rebases,
stashes, fetches, pushes and edits to tracked files show up within about a
second, without pressing Shift+F5. It only reads: no command in it changes your
repository.

![The gitkrab window](docs/screenshot.png)

## Install

Needs git, Rust 1.92 or newer and the GTK 4 development files (Fedora:
`gtk4-devel`, Debian/Ubuntu: `libgtk-4-dev`).

    cargo install --path .

Then run `gitkrab` in a repository, or `gitkrab PATH`.

To open a folder from the file manager with "Open With":

    cp gitkrab.desktop ~/.local/share/applications/

## Windows

There is a [Chocolatey](https://chocolatey.org) package, which also installs git
if necessary. It is not in Chocolatey's public repository yet. Until then,
download `gitkrab-chocolatey` from the latest successful run on the Actions page
(this needs a GitHub account), unpack it, and run this in that folder as
administrator:

    choco install gitkrab --source ".;https://community.chocolatey.org/api/v2/"

Then run `gitkrab` in a repository, or `gitkrab PATH`.

Without Chocolatey, install [Git for Windows](https://git-scm.com/download/win),
download `gitkrab-windows-x64` instead, and keep all its files together.
Double-click `gitkrab.exe`, or drag a repository's folder onto it.

To build the program for Windows on Linux, run `windows/build.sh`. It needs only
podman, and writes a zip file to `dist`.

## Keys

| Key | Action |
|---|---|
| Up, Down | Previous / next commit, wherever the focus is |
| Page Up, Page Down, Home, End | Move through the commits while the list has the focus |
| Ctrl+F | Search message, author, ref name or start of the commit ID |
| Enter, F3 / Shift+F3 | Next / previous match |
| Escape | From the search field back to the list |
| F5 | Read everything again (should not be necessary) |
| Ctrl+Q, Ctrl+W | Close |

## Copying commit IDs

Every commit you select puts its full ID (SHA) on the clipboard. The button at
the top left switches this off and on. The setting is remembered in
`~/.config/gitkrab/settings.ini`, or `%LOCALAPPDATA%\gitkrab` on Windows.

## Good to know

- When new commits arrive, the list scrolls to the top. The selected commit
  stays selected. Other changes, such as a checkout, don't scroll the list.
- It never contacts a remote. `origin/...` moves when something else runs
  `git fetch`, `pull` or `push`.
- If the system runs out of file watches, a red bar says so and the program
  checks every 2 seconds instead.
- A detached HEAD moving in *another* linked worktree is only noticed with the
  next change or F5. Branches in other worktrees update normally.
- Diffs over 2 MB and lines over 2000 characters are cut off, with a note.
- Not included, unlike gitk: searching by path or changed text, the context
  menu, and gitk's settings.

## Development

    cargo test
    cargo clippy --all-targets -- -D warnings

[docs/rust-notes.md](docs/rust-notes.md) explains how the code works and which
Rust concepts it uses.

## License

[MIT](LICENSE)
