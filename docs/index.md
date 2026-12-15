# gitkrab

Like `gitk --all`, but it refreshes itself.

Commits, branch switches, rebases, stashes, fetches, pushes and edits to tracked
files show up within about a second, without pressing Shift+F5.

![The gitkrab window](screenshot.png#only-light)
![The gitkrab window in dark mode](screenshot-dark.png#only-dark)

- **Familiar:** the layout, colours and labels follow gitk.
- **Steady:** the selected commit stays selected when the history changes, and
  stays in place when you move the divider.
- **Safe:** it only reads. Nothing in it changes your repository.
- **Light or dark:** it follows the system, or the button at the top.
- **Easy to tell apart:** each repository can have its own color.
- **Readable:** Ctrl+Plus and Ctrl+Minus make the text larger or smaller, as in
  a browser.
- **Fast:** a test repository with 100,000 commits loads in under half a second.

[Install it](install.md), then see [how to use it](usage.md). It is written in
Rust, and [How it works](how-it-works.md) explains the code to people who are
learning the language.
