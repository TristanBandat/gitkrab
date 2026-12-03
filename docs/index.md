# gitkrab

Like `gitk --all`, but it refreshes itself.

Commits, branch switches, rebases, stashes, fetches, pushes and edits to tracked
files show up within about a second, without pressing Shift+F5.

![The gitkrab window](screenshot.png)

- **Familiar:** the layout, colours and labels follow gitk.
- **Steady:** the selected commit stays selected when the history changes.
- **Safe:** it only reads. Nothing in it changes your repository.
- **Fast:** a test repository with 100,000 commits loads in under half a second.

[Install it](install.md), then see [how to use it](usage.md). It is written in
Rust, and [How it works](how-it-works.md) explains the code to people who are
learning the language.
