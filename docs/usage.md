# Usage

Run `gitkrab` anywhere in a repository, or `gitkrab PATH`. Each start opens its
own window. `gitkrab --version` shows the version, `gitkrab --help` the options.

## Keys

| Key | Action |
|---|---|
| Up, Down | Previous / next commit, wherever the focus is |
| Page Up, Page Down, Home, End | Move through the commits while the list has the focus |
| Ctrl+F | Search message, author, ref name or start of the commit ID |
| Enter, F3 / Shift+F3 | Next / previous match |
| Escape | From the search field back to the list |
| F5 | Read everything again (should not be necessary) |
| Ctrl+Plus, Ctrl+Minus, Ctrl+0 | Larger / smaller / normal text in the commit list and the diff; Ctrl and the mouse wheel work too |
| Ctrl+Q, Ctrl+W | Close |

## Uncommitted changes

Two rows appear directly above the checked-out commit when there is something to
show, as in gitk:

- **Red:** changes to tracked files that are not staged
- **Green:** staged changes that are not committed

Select one to see its diff, which also updates while you edit. Untracked files
are not shown until you `git add` them.

## Copying commit IDs

Every commit you select puts its full ID (SHA) on the clipboard. The first
button at the top left switches this off and on.

## Light and dark

At first gitkrab looks the way the system is set. The moon button next to the
copy button switches between light and dark. From then on, your choice applies
regardless of the system setting. In dark mode the title and the icons on the
header turn dark too, and the search field takes the header's color.

Some themes come in a light and a dark version, such as Ubuntu's `Yaru-olive`
and `Yaru-olive-dark`. With those, the button switches between the two, as the
system settings do.

## A color for each repository

With several gitkrab windows open, a color for each repository tells them apart.
The palette button next to the moon offers ten colors, and "Other Color…" any
other. The header, the selection and the divider take that color, and on
Windows the title bar too. In light mode the title and the icons on the header
are white, or black on light colors such as yellow; in dark mode they are dark.
Each repository keeps its own color; the others stay orange.

## Text size

Ctrl+Plus and Ctrl+Minus make the text in the commit list and the diff larger
or smaller, from 50% to 300%, and Ctrl+0 goes back to normal. Ctrl and the mouse
wheel do the same. While the size changes, it is shown in the middle of the
window. The graph and the columns grow with the text.

## Settings

The buttons, the text size and the colors are remembered in
`~/.config/gitkrab/settings.ini`, or `%LOCALAPPDATA%\gitkrab\settings.ini` on
Windows. To follow the system's light or dark again, delete the `dark-mode`
line there. The colors are under `[colors]`, one line for each repository; to
go back to orange, delete its line.

## Good to know

- When new commits arrive, the list scrolls to the top. The selected commit
  stays selected. Other changes, such as a checkout, don't scroll the list.
- Moving the divider between the two halves keeps the selected commit at the
  same height, or at the lower edge if the list gets too short.
- On Windows the window has the normal Windows frame, so snapping works. The
  buttons sit in a bar below it. It is drawn without the graphics card, which
  makes resizing smooth there; to try GTK's other renderers, set
  `GSK_RENDERER` to `gl` or `vulkan` before starting it.
- It never contacts a remote. `origin/...` moves when something else runs
  `git fetch`, `pull` or `push`.
- If the system runs out of file watches, a red bar says so and the program
  checks every 2 seconds instead.
- A detached HEAD moving in *another* linked worktree is only noticed with the
  next change or F5. Branches in other worktrees update normally.
- Diffs over 2 MB and lines over 2000 characters are cut off, with a note.
- If it starts slowly, run it from a terminal with `GITKRAB_TIMING=1` set. It
  then prints how long each step of the start took, and every git command.
  With `GITKRAB_TIMING=all`, GLib's and GTK's own messages appear in between,
  which shows where GTK spends its time. On Windows, where it has no console,
  write it into a file. In PowerShell:
  `$env:GITKRAB_TIMING = "1"`, then
  `Start-Process gitkrab -RedirectStandardError timing.txt`. In `cmd`:
  `set GITKRAB_TIMING=1`, then `gitkrab 2> timing.txt`.
- Not included, unlike gitk: searching by path or changed text, the context
  menu, and gitk's settings.
