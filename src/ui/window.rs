//! Puts the window together and connects it to the worker thread.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::git::{DiffTarget, Repo};
use crate::snapshot::{Row, RowKind, Snapshot};
use crate::ui::accent::{self, Color};
use crate::ui::commit_list::{Cause, CommitList, Direction};
use crate::ui::details::Details;
use crate::ui::text_size::{self, Change};
use crate::ui::theme;
use crate::worker::{Update, Worker};
use crate::{settings, timing};

/// The colors it uses are defined in `accent.rs`.
const CSS: &str = "
    /* The header bar, or on Windows the toolbar below the title bar. */
    headerbar, headerbar:backdrop, .toolbar {
        background: @gitkrab_accent;
        color: @gitkrab_accent_text;
        box-shadow: none;
    }
    /* The title, our own buttons and the window's. Not those in the color
       menu, which opens below the header but belongs to it. A menu button
       holds its button one level deeper. */
    headerbar .title,
    headerbar box.start > button, headerbar box.start > menubutton > button,
    headerbar box.end > button, headerbar windowcontrols button,
    .toolbar > button, .toolbar > menubutton > button {
        color: @gitkrab_header_fg;
    }
    /* Only our own buttons: those to minimize, maximize and close the window
       are deeper down, in windowcontrols, and the theme draws them itself. */
    headerbar box.start > button, headerbar box.start > menubutton > button,
    headerbar box.end > button, .toolbar > button, .toolbar > menubutton > button {
        background: alpha(black, 0.12);
    }
    headerbar box.start > button:hover, headerbar box.start > menubutton > button:hover,
    headerbar box.end > button:hover, .toolbar > button:hover,
    .toolbar > menubutton > button:hover {
        background: alpha(black, 0.2);
    }
    headerbar box.start > button:checked, headerbar box.start > menubutton > button:checked,
    headerbar box.end > button:checked, .toolbar > button:checked,
    .toolbar > menubutton > button:checked {
        background: alpha(black, 0.32);
    }
    /* The theme draws those as circles, on their icon. In the same shades,
       instead of the theme's own, which are light in dark mode. */
    headerbar windowcontrols button > image {
        background: alpha(black, 0.12);
    }
    headerbar windowcontrols button:hover > image {
        background: alpha(black, 0.2);
    }
    headerbar windowcontrols button:active > image {
        background: alpha(black, 0.32);
    }
    .toolbar { padding: 6px; }

    .commits > listview > row > cell { padding: 0 6px; }
    .commits > listview > row > cell:first-child { padding: 0; }
    .commits > listview > row:selected,
    .commits > listview > row:selected > cell {
        color: @theme_text_color;
    }
    .commits > listview > row:selected {
        background-color: alpha(@theme_selected_bg_color, 0.28);
    }
    .halves > separator {
        min-height: 7px;
        /* Not only the colour: themes like Yaru draw an image over it. */
        background: @gitkrab_accent;
    }
    .halves > separator:hover {
        background: mix(@gitkrab_accent, black, 0.25);
    }
    .status { padding: 3px 8px; }
    .status.problem { background: #c30000; color: white; }
    .not-found { color: #e03030; }
    .color-choice {
        min-width: 24px;
        min-height: 24px;
        padding: 0;
        border-radius: 50%;
        box-shadow: inset 0 0 0 1px alpha(black, 0.2);
    }
    .color-choice image { -gtk-icon-size: 16px; }
    .text-size-indicator {
        background: alpha(black, 0.7);
        color: white;
        font-size: 1.5em;
        font-weight: bold;
        padding: 10px 22px;
        border-radius: 12px;
    }
";

struct Window {
    window: gtk::ApplicationWindow,
    list: Rc<CommitList>,
    details: Rc<Details>,
    search: gtk::SearchEntry,
    status: gtk::Label,
    worker: Worker,
    text_size: text_size::Indicator,
}

pub fn show_repo(app: &gtk::Application, repo: Repo) {
    let saved = settings::load_color(&repo.root).and_then(|text| Color::parse(&text));
    accent::set(saved.unwrap_or(accent::DEFAULT));
    load_css();
    let name = repo.name();
    let root = repo.root.clone();
    let (worker, updates) = Worker::start(repo.clone());

    let details = Details::new(repo);
    let for_list = details.clone();
    let copy_id = gtk::ToggleButton::builder()
        .icon_name("edit-copy-symbolic")
        .tooltip_text("Copy the commit ID (SHA) when selecting a commit")
        .active(settings::load_copy_id())
        .build();
    let for_copying = copy_id.clone();
    let list = CommitList::new(move |target, cause| {
        // Merely opening the program must not replace the clipboard.
        if for_copying.is_active() && cause == Cause::User {
            copy_commit_id(&for_copying, &target);
        }
        for_list.show(target);
    });
    let weak = Rc::downgrade(&list);
    copy_id.connect_toggled(move |button| {
        if button.is_active()
            && let Some(target) = weak.upgrade().and_then(|list| list.selected())
        {
            copy_commit_id(button, &target);
        }
        if let Err(error) = settings::save_copy_id(button.is_active()) {
            eprintln!("gitkrab: cannot save the settings: {error:#}");
        }
    });

    if let Some(dark) = settings::load_dark_mode() {
        theme::set_dark(dark);
    }
    let dark_mode = gtk::ToggleButton::builder()
        .icon_name("gitkrab-dark-mode-symbolic")
        .tooltip_text("Dark mode")
        .active(theme::is_dark())
        .build();
    accent::set_dark(theme::is_dark());
    let for_colors = details.clone();
    dark_mode.connect_toggled(move |button| {
        theme::set_dark(button.is_active());
        accent::set_dark(button.is_active());
        for_colors.set_dark(button.is_active());
        if let Err(error) = settings::save_dark_mode(button.is_active()) {
            eprintln!("gitkrab: cannot save the settings: {error:#}");
        }
    });

    if let Some(percent) = settings::load_text_size() {
        text_size::set(percent);
        list.resize_columns(text_size::NORMAL);
    }

    let color = color_button(root);

    let search = gtk::SearchEntry::builder()
        .placeholder_text("Search message, author, ref or ID")
        .width_chars(32)
        .build();
    let previous = gtk::Button::from_icon_name("go-up-symbolic");
    previous.set_tooltip_text(Some("Previous match (Shift+F3)"));
    let next = gtk::Button::from_icon_name("go-down-symbolic");
    next.set_tooltip_text(Some("Next match (F3)"));
    // Left and right.
    let tools: [&[&gtk::Widget]; 2] = [
        &[copy_id.upcast_ref(), dark_mode.upcast_ref(), color.upcast_ref()],
        &[search.upcast_ref(), previous.upcast_ref(), next.upcast_ref()],
    ];

    let panes = gtk::Paned::builder()
        .orientation(gtk::Orientation::Vertical)
        .wide_handle(true)
        .css_classes(["halves", text_size::CSS_CLASS])
        .start_child(&list.widget)
        .end_child(&details.widget)
        .shrink_start_child(false)
        .shrink_end_child(false)
        .position(380)
        .vexpand(true)
        .build();
    let status = gtk::Label::builder()
        .label("Reading commits…")
        .xalign(0.0)
        .wrap(true)
        .css_classes(["status"])
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(format!("{name} - gitkrab"))
        .default_width(1200)
        .default_height(850)
        .child(&content)
        .build();
    // A header bar makes GTK draw the window frame itself, which Windows can't
    // snap or resize properly (see main.rs). There the buttons go into a
    // toolbar below the native frame.
    if cfg!(windows) {
        content.append(&toolbar(&tools));
    } else {
        window.set_titlebar(Some(&header_bar(&tools)));
    }
    let text_size = text_size::Indicator::new();
    let overlay = gtk::Overlay::builder().child(&panes).build();
    overlay.add_overlay(text_size.widget());
    content.append(&overlay);
    content.append(&status);

    theme::follow_in_title_bars();

    let this = Rc::new(Window { window, list, details, search, status, worker, text_size });
    this.connect_search(&previous, &next);
    this.connect_keys();
    this.connect_wheel();

    // Runs on the main thread, but only while there is an update to handle;
    // at every `await` GTK can go on with its own work.
    let for_updates = this.clone();
    glib::spawn_future_local(async move {
        while let Ok(update) = updates.recv().await {
            for_updates.apply(update);
        }
    });
    this.list.grab_focus();
    this.window.present();
    timing::mark(|| "window shown".into());
    if timing::enabled() {
        // Called when GTK starts drawing the first frame.
        this.window.add_tick_callback(|_, _| {
            timing::mark(|| "first frame".into());
            glib::ControlFlow::Break
        });
    }
}

impl Window {
    fn apply(&self, update: Update) {
        let rows = update.snapshot.rows.len();
        self.status.set_text(update.warning.as_deref().unwrap_or(&describe(&update.snapshot)));
        if update.warning.is_some() {
            self.status.add_css_class("problem");
        } else {
            self.status.remove_css_class("problem");
        }
        self.list.update(update.snapshot);
        timing::mark(|| format!("{rows} rows in the list"));

        // A commit never changes, but uncommitted changes do. If they were
        // just committed, keep showing them until something else is selected.
        if let Some(target @ (DiffTarget::Unstaged | DiffTarget::Staged)) = self.details.target()
            && self.list.contains(&target)
        {
            self.details.show(target);
        }
    }

    fn find(&self, direction: Direction, include_current: bool) {
        let query = self.search.text();
        let found = query.is_empty() || self.list.find(&query, direction, include_current);
        if found {
            self.search.remove_css_class("not-found");
        } else {
            self.search.add_css_class("not-found");
        }
    }

    fn connect_search(self: &Rc<Self>, previous: &gtk::Button, next: &gtk::Button) {
        let this = self.clone();
        next.connect_clicked(move |_| this.find(Direction::Down, false));
        let this = self.clone();
        previous.connect_clicked(move |_| this.find(Direction::Up, false));
        let this = self.clone();
        self.search.connect_activate(move |_| this.find(Direction::Down, false));
        let this = self.clone();
        self.search.connect_search_changed(move |_| this.find(Direction::Down, true));
        let this = self.clone();
        self.search.connect_stop_search(move |_| this.list.grab_focus());
    }

    fn change_text_size(&self, change: Change) {
        let old = text_size::percent();
        let new = text_size::changed(old, change);
        // Also at the smallest or largest size, to show why nothing changes.
        if new == old {
            self.text_size.show();
            return;
        }
        text_size::set(new);
        self.list.resize_columns(old);
        self.text_size.show();
        if let Err(error) = settings::save_text_size(new) {
            eprintln!("gitkrab: cannot save the settings: {error:#}");
        }
    }

    /// Ctrl and the mouse wheel, as in a browser.
    fn connect_wheel(self: &Rc<Self>) {
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        // Before the list or the diff scrolls.
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        // A touchpad scrolls in small steps: these add up to whole ones.
        let turned = std::cell::Cell::new(0.0);
        let this = self.clone();
        wheel.connect_scroll(move |wheel, _, dy| {
            if !wheel.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                turned.set(0.0);
                return glib::Propagation::Proceed;
            }
            turned.set(turned.get() + dy);
            while turned.get().abs() >= 1.0 {
                let up = turned.get() < 0.0;
                this.change_text_size(if up { Change::Larger } else { Change::Smaller });
                turned.set(turned.get() + if up { 1.0 } else { -1.0 });
            }
            glib::Propagation::Stop
        });
        self.window.add_controller(wheel);
    }

    fn connect_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        // Before the focused widget gets the key.
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = self.clone();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let control = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
            let modified = modifiers.intersects(
                gdk::ModifierType::CONTROL_MASK
                    | gdk::ModifierType::SHIFT_MASK
                    | gdk::ModifierType::ALT_MASK,
            );
            match key {
                // As in gitk, these work wherever the focus is.
                gdk::Key::Up | gdk::Key::KP_Up if !modified => this.list.step(Direction::Up),
                gdk::Key::Down | gdk::Key::KP_Down if !modified => this.list.step(Direction::Down),
                gdk::Key::F5 => this.worker.reload(),
                gdk::Key::F3 if shift => this.find(Direction::Up, false),
                gdk::Key::F3 => this.find(Direction::Down, false),
                gdk::Key::f if control => {
                    this.search.grab_focus();
                }
                gdk::Key::q | gdk::Key::w if control => this.window.close(),
                // Plus is Shift+= on many keyboards, so = works too.
                gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add if control => {
                    this.change_text_size(Change::Larger);
                }
                gdk::Key::minus | gdk::Key::KP_Subtract if control => {
                    this.change_text_size(Change::Smaller);
                }
                gdk::Key::_0 | gdk::Key::KP_0 if control => this.change_text_size(Change::Normal),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        self.window.add_controller(keys);
    }
}

/// The toggles on the left, the search on the right.
fn header_bar([start, end]: &[&[&gtk::Widget]; 2]) -> gtk::HeaderBar {
    let header = gtk::HeaderBar::new();
    for widget in *start {
        header.pack_start(*widget);
    }
    // `pack_end` fills from the right edge inwards.
    for widget in end.iter().rev() {
        header.pack_end(*widget);
    }
    header
}

/// The same layout as `header_bar`, as an ordinary row in the window.
fn toolbar([start, end]: &[&[&gtk::Widget]; 2]) -> gtk::Box {
    let toolbar = gtk::Box::builder().spacing(6).css_classes(["toolbar"]).build();
    for widget in *start {
        toolbar.append(*widget);
    }
    let space = gtk::Box::builder().hexpand(true).build();
    toolbar.append(&space);
    for widget in *end {
        toolbar.append(*widget);
    }
    toolbar
}

/// Opens a choice of colors for the header of this repository's window.
fn color_button(root: PathBuf) -> gtk::MenuButton {
    let grid = gtk::Grid::builder().row_spacing(6).column_spacing(6).build();
    let other = gtk::Button::with_label("Other Color…");
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    content.append(&grid);
    content.append(&other);
    let popover = gtk::Popover::builder().child(&content).build();
    let button = gtk::MenuButton::builder()
        .icon_name("gitkrab-color-symbolic")
        .tooltip_text("Color of this repository's window")
        .popover(&popover)
        .build();

    let root = Rc::new(root);
    let choose = {
        let root = root.clone();
        move |color: Color| {
            accent::set(color);
            theme::refresh_title_bars();
            if let Err(error) = settings::save_color(&root, &color.hex()) {
                eprintln!("gitkrab: cannot save the settings: {error:#}");
            }
        }
    };
    let mut swatches = Vec::new();
    let mut css = String::new();
    for (index, (color, name)) in accent::CHOICES.into_iter().enumerate() {
        let class = format!("color-choice-{index}");
        css += &format!(
            ".{class} {{ background: {}; color: {}; }}\n",
            color.hex(),
            color.text().hex()
        );
        let tick = gtk::Image::new();
        let swatch = gtk::Button::builder()
            .child(&tick)
            .tooltip_text(name)
            .css_classes(["color-choice", class.as_str()])
            .build();
        let (choose, popover) = (choose.clone(), popover.downgrade());
        swatch.connect_clicked(move |_| {
            choose(color);
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
        });
        grid.attach(&swatch, (index % 5) as i32, (index / 5) as i32, 1, 1);
        swatches.push((color, tick));
    }
    add_css(&css);
    // A tick on the current color, whenever the menu opens.
    popover.connect_show(move |_| {
        for (color, tick) in &swatches {
            let current = *color == accent::current();
            tick.set_icon_name(current.then_some("object-select-symbolic"));
        }
    });

    let for_dialog = popover.downgrade();
    other.connect_clicked(move |other| {
        let parent = other.root().and_downcast::<gtk::Window>();
        if let Some(popover) = for_dialog.upgrade() {
            popover.popdown();
        }
        // The main window stays usable while it is open; a second click
        // brings it to the front instead of opening another one.
        if let Some(open) = color_dialogs().next() {
            open.present();
            return;
        }
        // GLib would end the whole program if GTK's dialog can't find its
        // settings (#62).
        if !has_schema(COLOR_CHOOSER_SCHEMA) {
            let alert = gtk::AlertDialog::builder()
                .message("Cannot open the color dialog")
                .detail(format!(
                    "GTK's settings schema {COLOR_CHOOSER_SCHEMA} is not installed. \
                     The ten colors in the menu still work."
                ))
                .build();
            alert.show(parent.as_ref());
            return;
        }
        let choose = choose.clone();
        glib::spawn_future_local(async move {
            // A modal dialog would be attached to the main window by GNOME,
            // so moving it would move both. This way it is a window of its
            // own, opened over the middle of the main window.
            let dialog =
                gtk::ColorDialog::builder().title("Color").with_alpha(false).modal(false).build();
            let initial = accent::current().to_rgba();
            // An error here only means that the dialog was cancelled.
            if let Ok(rgba) = dialog.choose_rgba_future(parent.as_ref(), Some(&initial)).await {
                choose(Color::from_rgba(&rgba));
            }
        });
        // GTK opens the dialog when the code above first runs, which is
        // before this.
        glib::idle_add_local_once(fit_color_dialogs);
    });
    button
}

/// GTK's color dialog puts its content in a scrolled area of at most 262
/// pixels, so its editor needs scrolling, and centers it in its window.
/// When the window is larger than the content, Windows then draws the
/// content at the left but takes clicks for it in the middle (#62). Without
/// scrolling, the window is always as large as what it shows, and grows when
/// the editor opens; filling the window keeps clicks where things are drawn.
fn fit_color_dialogs() {
    for dialog in color_dialogs() {
        // It isn't modal, so it would outlive a closed main window.
        dialog.set_destroy_with_parent(true);
        // Always as large as what it shows: nothing to gain from resizing.
        dialog.set_resizable(false);
        dialog.set_halign(gtk::Align::Fill);
        dialog.set_valign(gtk::Align::Fill);
        let mut widgets = vec![dialog.clone().upcast::<gtk::Widget>()];
        while let Some(widget) = widgets.pop() {
            if let Some(scrolled) = widget.downcast_ref::<gtk::ScrolledWindow>() {
                scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Never);
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                child = next.next_sibling();
                widgets.push(next);
            }
        }
    }
}

/// The open color dialogs, which GtkColorDialog makes.
fn color_dialogs() -> impl Iterator<Item = gtk::Window> {
    #[allow(deprecated)] // the dialog GtkColorDialog opens is this one
    let is_color_dialog = |window: &gtk::Window| window.is::<gtk::ColorChooserDialog>();
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|window| window.downcast::<gtk::Window>().ok())
        .filter(move |window| is_color_dialog(window) && window.is_visible())
}

/// What GTK's color dialog reads its custom colors from.
const COLOR_CHOOSER_SCHEMA: &str = "org.gtk.gtk4.Settings.ColorChooser";

fn has_schema(id: &str) -> bool {
    gio::SettingsSchemaSource::default().is_some_and(|source| source.lookup(id, true).is_some())
}

fn copy_commit_id(widget: &impl IsA<gtk::Widget>, target: &DiffTarget) {
    if let DiffTarget::Commit(id) = target {
        widget.clipboard().set_text(id);
    }
}

fn describe(snapshot: &Snapshot) -> String {
    let is_commit = |row: &&Arc<Row>| matches!(row.kind, RowKind::Commit(_));
    let commits = snapshot.rows.iter().filter(is_commit).count();
    let place = match (&snapshot.head.branch, &snapshot.head.commit) {
        (Some(branch), _) => format!("On branch {branch}"),
        (None, Some(commit)) => format!("HEAD detached at {}", &commit[..commit.len().min(10)]),
        (None, None) => "No branch".to_string(),
    };
    match commits {
        0 => format!("{place}, no commits yet"),
        1 => format!("{place}, 1 commit"),
        _ => format!("{place}, {commits} commits"),
    }
}

/// For a start without a terminal, such as a double click, outside of any
/// repository: shows the problem and lets the user choose a folder.
pub fn show_chooser(app: &gtk::Application, problem: &str) {
    let label = gtk::Label::builder().label(problem).wrap(true).selectable(true).build();
    let button = gtk::Button::builder()
        .label("Open Repository…")
        .halign(gtk::Align::Center)
        .css_classes(["suggested-action"])
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();
    content.append(&label);
    content.append(&button);
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("gitkrab")
        .default_width(450)
        .child(&content)
        .build();
    theme::follow_in_title_bars();

    let (app, parent) = (app.clone(), window.clone());
    button.connect_clicked(move |_| {
        let (app, parent, label) = (app.clone(), parent.clone(), label.clone());
        glib::spawn_future_local(async move {
            let dialog = gtk::FileDialog::builder().title("Open Repository").build();
            // An error here only means that the dialog was cancelled.
            let Ok(folder) = dialog.select_folder_future(Some(&parent)).await else { return };
            let Some(path) = folder.path() else { return };
            match Repo::discover(&path) {
                Ok(repo) => {
                    show_repo(&app, repo);
                    parent.close();
                }
                Err(error) => label.set_text(&format!("{error:#}")),
            }
        });
    });
    button.grab_focus();
    window.present();
}

fn load_css() {
    add_css(CSS);
}

fn add_css(css: &str) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(css);
    if let Some(display) = gdk::Display::default() {
        let priority = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;
        gtk::style_context_add_provider_for_display(&display, &provider, priority);
    }
}
