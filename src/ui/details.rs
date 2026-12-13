//! The lower half of the window: the selected commit's patch and files.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib, pango};

use crate::git::{DiffTarget, Repo};
use crate::patch::{self, Patch, Style};

pub struct Details {
    pub widget: gtk::Paned,
    repo: Repo,
    text: gtk::TextView,
    files: gtk::StringList,
    file_selection: gtk::SingleSelection,
    patch: RefCell<Patch>,
    target: RefCell<Option<DiffTarget>>,
    /// Counts the requests, to recognise results that are no longer wanted.
    request: Cell<u64>,
}

impl Details {
    pub fn new(repo: Repo) -> Rc<Details> {
        let text = gtk::TextView::builder()
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .left_margin(6)
            .right_margin(6)
            .build();
        create_tags(&text.buffer());

        let files = gtk::StringList::new(&[]);
        let file_selection = gtk::SingleSelection::builder()
            .model(&files)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                let label = gtk::Label::builder()
                    .xalign(0.0)
                    // The end of a path says more than its start.
                    .ellipsize(pango::EllipsizeMode::Start)
                    .build();
                item.set_child(Some(&label));
            }
        });
        factory.connect_bind(|_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
            let name = item.item().and_downcast::<gtk::StringObject>();
            let label = item.child().and_downcast::<gtk::Label>();
            if let (Some(name), Some(label)) = (name, label) {
                label.set_text(&name.string());
                label.set_tooltip_text(Some(&name.string()));
            }
        });
        let file_list = gtk::ListView::builder()
            .model(&file_selection)
            .factory(&factory)
            .single_click_activate(true)
            .build();

        let text_scroll = gtk::ScrolledWindow::builder().child(&text).hexpand(true).build();
        let file_scroll = gtk::ScrolledWindow::builder()
            .child(&file_list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .width_request(150)
            .build();
        let widget = gtk::Paned::builder()
            .orientation(gtk::Orientation::Horizontal)
            .start_child(&text_scroll)
            .end_child(&file_scroll)
            .resize_end_child(false)
            .shrink_start_child(false)
            .shrink_end_child(false)
            .position(860)
            .build();

        let details = Rc::new(Details {
            widget,
            repo,
            text,
            files,
            file_selection,
            patch: RefCell::default(),
            target: RefCell::default(),
            request: Cell::new(0),
        });
        let weak = Rc::downgrade(&details);
        file_list.connect_activate(move |_, position| {
            if let Some(details) = weak.upgrade() {
                details.jump_to_file(position as usize);
            }
        });
        details
    }

    pub fn target(&self) -> Option<DiffTarget> {
        self.target.borrow().clone()
    }

    /// Loads the patch in the background and then shows it.
    pub fn show(self: &Rc<Self>, target: DiffTarget) {
        let request = self.request.get() + 1;
        self.request.set(request);
        let same_target = self.target.borrow().as_ref() == Some(&target);
        self.target.replace(Some(target.clone()));

        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            // Holding down an arrow key passes many commits. Don't start git
            // for those that are only passed.
            glib::timeout_future(Duration::from_millis(40)).await;
            let Some(details) = weak.upgrade() else { return };
            if details.request.get() != request {
                return;
            }
            let repo = details.repo.clone();
            let loaded = gio::spawn_blocking(move || {
                repo.diff(&target).map(|raw| patch::parse(&raw)).unwrap_or_else(|error| Patch {
                    text: format!("Cannot show this: {error:#}"),
                    ..Patch::default()
                })
            })
            .await;
            if let Ok(patch) = loaded
                && details.request.get() == request
            {
                details.display(patch, same_target);
            }
        });
    }

    fn display(&self, patch: Patch, keep_position: bool) {
        if *self.patch.borrow() == patch {
            return;
        }
        let scrolled = self.text.vadjustment();
        let old_position = scrolled.as_ref().map_or(0.0, |scrolled| scrolled.value());

        let buffer = self.text.buffer();
        buffer.set_text(&patch.text);
        // Light text means that the theme is dark.
        let text = self.text.color();
        set_tag_colors(&buffer, text.red() + text.green() + text.blue() > 1.5);
        for section in &patch.sections {
            if let Some(tag) = tag_name(section.style) {
                let start = buffer.iter_at_offset(section.start as i32);
                let end = buffer.iter_at_offset(section.end as i32);
                buffer.apply_tag_by_name(tag, &start, &end);
            }
        }
        let names: Vec<&str> = patch.files.iter().map(|file| file.name.as_str()).collect();
        self.files.splice(0, self.files.n_items(), &names);
        self.file_selection.set_selected(gtk::INVALID_LIST_POSITION);
        self.patch.replace(patch);

        let position = if keep_position { old_position } else { 0.0 };
        if let Some(scrolled) = scrolled {
            // After the new text has been measured.
            glib::idle_add_local_once(move || scrolled.set_value(position));
        }
    }

    fn jump_to_file(&self, index: usize) {
        let patch = self.patch.borrow();
        let Some(file) = patch.files.get(index) else { return };
        let buffer = self.text.buffer();
        let start = buffer.iter_at_offset(file.start as i32);
        // A mark, unlike an iterator, still works after GTK has measured the
        // lines in between, which it does lazily.
        let mark = match buffer.mark("file") {
            Some(mark) => {
                buffer.move_mark(&mark, &start);
                mark
            }
            None => buffer.create_mark(Some("file"), &start, true),
        };
        self.text.scroll_to_mark(&mark, 0.0, true, 0.0, 0.0);
    }

    /// After a switch between light and dark.
    pub fn set_dark(&self, dark: bool) {
        set_tag_colors(&self.text.buffer(), dark);
    }
}

fn set_tag_colors(buffer: &gtk::TextBuffer, dark: bool) {
    for (name, light_theme, dark_theme) in [
        ("added", "#008000", "#70d070"),
        ("removed", "#c30000", "#ff8080"),
        ("hunk", "#0000ff", "#80a8ff"),
        ("file", "#000000", "#ffffff"),
    ] {
        if let Some(tag) = buffer.tag_table().lookup(name) {
            tag.set_foreground(Some(if dark { dark_theme } else { light_theme }));
            if name == "file" {
                tag.set_paragraph_background(Some(if dark { "#505050" } else { "#d0d0d0" }));
            }
        }
    }
}

fn create_tags(buffer: &gtk::TextBuffer) {
    for name in ["added", "removed", "hunk", "file"] {
        buffer.tag_table().add(&gtk::TextTag::new(Some(name)));
    }
}

fn tag_name(style: Style) -> Option<&'static str> {
    match style {
        Style::Plain => None,
        // Both get the grey background.
        Style::CommitHeader | Style::FileHeader => Some("file"),
        Style::HunkHeader => Some("hunk"),
        Style::Added => Some("added"),
        Style::Removed => Some("removed"),
    }
}
