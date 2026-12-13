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

## Documentation

**Website: https://tristanbandat.github.io/gitkrab/**

- [Installation](docs/install.md) on Linux and Windows
- [Usage](docs/usage.md): keys, copying commit IDs, light and dark, text size,
  limits
- [How it works](docs/how-it-works.md), and the Rust in it

## Development

    cargo run -- PATH_TO_A_REPOSITORY
    cargo test
    cargo clippy --all-targets -- -D warnings

The [website](https://tristanbandat.github.io/gitkrab/) is made from `docs/`
with [Zensical](https://zensical.org) and updates itself on every push. To
preview it:

    uvx zensical serve

## License

[MIT](LICENSE). The Windows packages contain other libraries; their licenses are
in the `licenses` folder there.

The icon is [Ferris](https://rustacean.net) the crab by Karen Rustad Tölva
(public domain), with a git badge.
