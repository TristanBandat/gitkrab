# How it works, and the Rust in it

Read the files in this order. Each part builds on the previous one, and each
ends with something to try.

```
.git changes -> watcher.rs -> worker.rs (thread) -> Snapshot -> ui/ (main thread)
                                 |  uses git.rs, graph.rs, snapshot.rs
```

## 1. `git.rs`: running git and parsing text

- **Structs and enums.** `Commit` groups values that belong together. `RefKind`
  is *one of* several possibilities. `DiffTarget::Commit(String)` shows that an
  enum case can carry data, so an "unstaged" target can't have a commit ID by
  accident.
- **`Option`** replaces "null". `Head.branch` is `None` when HEAD is detached,
  and the compiler makes every user of it handle that.
- **`Result` and `?`.** Running git can fail. `?` means: if this is an error,
  return it from this function; otherwise give me the value.
- **`String` and `&str`.** `String` owns its text. `&str` borrows text owned by
  someone else. `parse_commit(record: &str)` only looks at git's output, and
  calls `to_string()` for the parts that must outlive it.
- **Iterators.** `out.split('\0').filter_map(parse_commit).collect()` is a loop
  that parses each piece, drops the `None`s and collects the rest in a `Vec`.

*Try:* add the committer's name to `Commit`. The compiler errors lead you to
every place that has to change.

## 2. `graph.rs`: where the lines go

The comment at the top of the file explains the lanes.

- **Slices.** `layout(nodes: &[Node])` borrows any run of nodes. It doesn't
  care whether they are in a `Vec` or an array.
- **Lifetimes.** `Node<'a>` contains borrowed text. `'a` states that a `Node`
  can't outlive the commit it points into. This is the borrowing you know,
  applied to a struct.
- **`Vec<Option<Lane>>`.** A lane is either in use or free, and `None` is free.
- **Tests** are next to the code, in `mod tests`. `check` doesn't compare with a
  drawing; it follows each line and verifies that it arrives at the right
  parent. That also works for the random histories.

*Try:* make `free_lane` always add a new lane. Which tests fail, and why do the
others still pass?

## 3. `snapshot.rs` and `ui/`: the window

- **Shared ownership.** A value normally has one owner. `Rc<T>` allows several
  and frees the value with the last one. `Arc<T>` is the same, but safe to
  share between threads. Rows are `Arc<Row>`, because the worker and the window
  both use them.
- **`RefCell` and `Cell`.** GTK calls us with `&self`, which can't be changed.
  `RefCell` moves the borrow check from compile time to run time: `borrow()` to
  read, `replace()` to write. A conflict panics, so borrows are kept short.
- **Closures.** `connect_clicked(move |_| this.find(...))` passes a function
  that remembers `this`. `move` makes the closure own it, because it will run
  long after the current function has returned.
- **`thread_local!`.** `text_size.rs` and `accent.rs` keep the size, the color
  and their CSS in `static`s, which every window shares. A plain `static` must
  be safe to use from any thread, and a `Cell` or a GTK object isn't. `thread_local!` gives each thread
  its own copy, and GTK only ever uses one thread.
- **`Weak`.** If A owns B and B's closure owns A, neither is ever freed.
  `Rc::downgrade` gives a reference that doesn't count as an owner.
- **Traits and generics.** `factory<W: IsA<gtk::Widget>>` works for any widget
  type, including our own. You can write traits too: `Value` in `settings.rs` is
  implemented for `bool` and `i32`, so one `read<T: Value>` reads both kinds of
  setting, and the caller's type decides which.
- **Subclassing** in `graph_cell.rs`: GTK is a C library with classes, which Rust
  doesn't have. `mod imp` holds our data and overridden methods, and
  `glib::wrapper!` creates the type that the rest of the program uses.

- **Conditional compilation.** `#[cfg(windows)]` in `main.rs` removes the code
  below it on other systems; it isn't even compiled there. `cfg!(windows)` in
  `window.rs` is just `true` or `false`: both branches are compiled and checked,
  and the optimizer drops the unused one.
- **`unsafe`.** `std::env::set_var` is `unsafe` since Rust 2024, because another
  thread could read the environment at the same moment. The `SAFETY:` comment
  says why that can't happen there.

- **Build scripts.** Cargo runs `build.rs` before compiling the program. Here it
  packs the icons into the program, so the window has its icon wherever the
  program runs, and gives the Windows `.exe` its icon.

*Try:* change `LINE_COLORS` or `LANE_WIDTH` in `graph_cell.rs`.

## 4. `watcher.rs` and `worker.rs`: updating by itself

- **Threads.** `thread::spawn(move || ...)` runs the worker next to the window,
  so reading a large history doesn't freeze it.
- **Channels** connect them. What is sent is *moved*: the sender can't touch it
  any more, so both threads can never change the same value at once.
- **`Send`.** The compiler only lets suitable types cross threads. `Arc` may,
  `Rc` may not, and neither may GTK widgets. Many bugs in other languages are
  compile errors here.
- **`Drop`.** When `Worker` goes away, `drop` tells the thread to stop.

Three details make the difference between "works" and "mostly works":

1. Git replaces files instead of changing them, so directories are watched.
2. Reading must not cause events, or it would refresh forever. Hence
   `GIT_OPTIONAL_LOCKS=0` in `git.rs` and `EventKindMask::CORE`.
3. One `git rebase` causes hundreds of events. `wait_for_change` waits for a
   short silence, but never longer than a second.

*Try:* set `QUIET` to 3 seconds and commit something. Then see which tests in
`tests/live_updates.rs` notice.

## 5. `patch.rs` and `ui/details.rs`: the diff

- **State machine.** `Place` in `patch.rs` says where in the patch we are, since
  a line starting with `+` means different things in different places.
- **`async`.** `spawn_future_local` runs a function that can pause at `.await`.
  Meanwhile GTK keeps drawing. `spawn_blocking` does the slow part on another
  thread.
- **Outdated results.** If you select B while A is loading, A must not appear.
  Each request gets a number, and only the latest one is shown.

*Try:* remove the `request` check and hold down an arrow key.
