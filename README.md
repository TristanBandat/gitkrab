<img src="data/icons/io.github.gitkrab.svg" alt="" width="96" align="right">

# gitkrab

Like `gitk --all`, but it refreshes itself. Commits, branch switches, rebases,
stashes, fetches, pushes and edits to tracked files show up within about a
second, without pressing Shift+F5. It only reads: no command in it changes your
repository.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.png">
  <img alt="The gitkrab window" src="docs/screenshot.png">
</picture>

## Usage

    gitkrab            # in any directory of a repository
    gitkrab PATH       # or for the repository at PATH

| Key | Action |
|---|---|
| Up, Down | Previous / next commit |
| Ctrl+F, F3 / Shift+F3 | Search, next / previous match |
| Ctrl+Plus, Ctrl+Minus, Ctrl+0 | Larger / smaller / normal text |
| Ctrl+Q, Ctrl+W | Close |

Selecting a commit copies its ID; the buttons at the top left switch that and
dark mode, and give each repository its own color instead of the orange. All of
them and the text size are remembered. More in the
[usage guide](docs/usage.md).

## Documentation

**Website: https://tristanbandat.github.io/gitkrab/**

- [Installation](docs/install.md) on Linux and Windows
- [Usage](docs/usage.md): keys, copying commit IDs, light and dark, colors,
  text size, limits
- [How it works](docs/how-it-works.md), and the Rust in it

## Development

    cargo run -- PATH_TO_A_REPOSITORY
    cargo test
    cargo clippy --all-targets -- -D warnings

The [website](https://tristanbandat.github.io/gitkrab/) is made from `docs/`
with [Zensical](https://zensical.org) and updates itself on every push. To
preview it:

    uvx zensical serve

The screenshots show a demo repository that `tools/webshop.sh` creates. To
take new ones, open it with the times in UTC and the text one step smaller:

    tools/webshop.sh /tmp/webshop
    TZ=UTC cargo run -- /tmp/webshop

Press Ctrl+Minus once (90%), select "Respect the number of items in the
total", and capture the window at its default size, 1200×850, once in light and
once in dark mode, as `docs/screenshot.png` and `docs/screenshot-dark.png`.

## License

[MIT](LICENSE). The Windows packages contain other libraries; their licenses are
in the `licenses` folder there.

The icon is [Ferris](https://rustacean.net) the crab by Karen Rustad Tölva
(public domain), with a git badge.
