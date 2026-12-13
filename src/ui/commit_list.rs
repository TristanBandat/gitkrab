//! The upper half of the window: the list of commits.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use gtk::glib::BoxedAnyObject;
use gtk::prelude::*;
use gtk::{gio, glib, pango};

use crate::git::DiffTarget;
use crate::snapshot::{Row, RowKind, Snapshot, adds_commits, difference};
use crate::ui::graph_cell::GraphCell;
use crate::ui::text_size;

/// Rows that are visible without scrolling in a window of normal size.
const NEAR_TOP: usize = 8;

const AUTHOR_WIDTH: i32 = 180;
const DATE_WIDTH: i32 = 170;
const MIN_COMMIT_WIDTH: i32 = 150;

/// Why a row was selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    User,
    /// The program selects HEAD when it starts.
    Startup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Down,
    Up,
}

pub struct CommitList {
    pub widget: gtk::ScrolledWindow,
    view: gtk::ColumnView,
    /// The commit column, then the fixed ones.
    columns: [gtk::ColumnViewColumn; 3],
    store: gio::ListStore,
    selection: gtk::SingleSelection,
    snapshot: RefCell<Arc<Snapshot>>,
    selected: RefCell<Option<DiffTarget>>,
    /// Set while we change the list ourselves, to ignore GTK's signals.
    updating: Cell<bool>,
    cause: Cell<Cause>,
    /// How far the selected row is from the upper edge, while it is in view.
    /// When the divider moves, it stays there.
    anchor: Cell<Option<f64>>,
    page_size: Cell<f64>,
}

impl CommitList {
    /// `on_select` is called whenever another row is selected.
    pub fn new(on_select: impl Fn(DiffTarget, Cause) + 'static) -> Rc<CommitList> {
        let store = gio::ListStore::new::<BoxedAnyObject>();
        let selection = gtk::SingleSelection::builder()
            .model(&store)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let view = gtk::ColumnView::builder()
            .model(&selection)
            .css_classes(["commits"])
            .reorderable(false)
            .build();
        let commit_column = graph_column();
        view.append_column(&commit_column);
        let author_column = text_column("Author", AUTHOR_WIDTH, |row| match &row.kind {
            RowKind::Commit(commit) => commit.author.clone(),
            _ => String::new(),
        });
        view.append_column(&author_column);
        let date_column = text_column("Date", DATE_WIDTH, |row| match &row.kind {
            RowKind::Commit(commit) => commit.date.clone(),
            _ => String::new(),
        });
        // The last column fills what the others leave free. If the first one
        // did, it would grow back at once when the user makes it smaller.
        date_column.set_expand(true);
        view.append_column(&date_column);
        let widget = gtk::ScrolledWindow::builder().child(&view).vexpand(true).build();
        let columns = [commit_column, author_column, date_column];
        resize_with_window(&columns, &widget.hadjustment());

        let list = Rc::new(CommitList {
            widget,
            view,
            columns,
            store,
            selection,
            snapshot: RefCell::default(),
            selected: RefCell::default(),
            updating: Cell::new(false),
            cause: Cell::new(Cause::User),
            anchor: Cell::new(None),
            page_size: Cell::new(0.0),
        });
        list.connect_resizing();
        // A weak reference: the list owns the selection, so if the selection's
        // closure owned the list, neither could ever be freed.
        let weak = Rc::downgrade(&list);
        list.selection.connect_selected_notify(move |selection| {
            let Some(list) = weak.upgrade() else { return };
            if list.updating.get() {
                return;
            }
            let target = list.row(selection.selected()).map(|row| row.target());
            list.selected.replace(target.clone());
            if let Some(target) = target {
                on_select(target, list.cause.get());
            }
            list.remember_anchor();
        });
        list
    }

    /// Makes the author and date columns wider or narrower with the text, by
    /// as much as the text size changed since `old_percent`. The commit
    /// column makes room for them.
    pub fn resize_columns(&self, old_percent: i32) {
        let ratio = f64::from(text_size::percent()) / f64::from(old_percent);
        let [commit, others @ ..] = &self.columns;
        let mut grown = 0;
        for column in others {
            let width = column.fixed_width();
            let new_width = (f64::from(width) * ratio).round() as i32;
            column.set_fixed_width(new_width);
            grown += new_width - width;
        }
        // Before the window is shown, `resize_with_window` does this.
        if commit.fixed_width() > 0 {
            commit.set_fixed_width((commit.fixed_width() - grown).max(MIN_COMMIT_WIDTH));
        }
    }

    pub fn grab_focus(&self) {
        self.view.grab_focus();
    }

    pub fn selected(&self) -> Option<DiffTarget> {
        self.selected.borrow().clone()
    }

    /// Selects the row above or below, if there is one.
    pub fn step(&self, direction: Direction) {
        let snapshot = self.snapshot.borrow().clone();
        let next = match (self.selection.selected(), direction) {
            // The selected commit is gone, after a rebase for example. Go on
            // with what is on the screen.
            (gtk::INVALID_LIST_POSITION, _) => {
                self.top_row(&snapshot).and_then(|(target, _)| self.position(&target)).unwrap_or(0)
            }
            (current, Direction::Down) => current + 1,
            (current, Direction::Up) => current.saturating_sub(1),
        };
        if (next as usize) < snapshot.rows.len() {
            let flags = gtk::ListScrollFlags::SELECT | gtk::ListScrollFlags::FOCUS;
            self.view.scroll_to(next, None, flags, None);
        }
    }

    pub fn contains(&self, target: &DiffTarget) -> bool {
        self.position(target).is_some()
    }

    /// Shows a new snapshot and keeps the selection. New commits scroll the list
    /// to the top; after any other change, the same rows stay visible.
    pub fn update(&self, new: Arc<Snapshot>) {
        let old = self.snapshot.borrow().clone();
        // In most cases only the top of the list has changed. Replacing just
        // that is fast and doesn't disturb the rest.
        let Some(change) = difference(&old.rows, &new.rows) else {
            self.snapshot.replace(new);
            return;
        };
        let anchor =
            if adds_commits(&old.rows, &new.rows, change) { None } else { self.top_row(&old) };
        let added: Vec<BoxedAnyObject> = new.rows[change.start..change.start + change.added]
            .iter()
            .map(|row| BoxedAnyObject::new(row.clone()))
            .collect();

        self.updating.set(true);
        self.store.splice(change.start as u32, change.removed as u32, &added);
        self.snapshot.replace(new.clone());
        let selected = self.selected.borrow().clone();
        let position = selected.and_then(|target| self.position(&target));
        self.selection.set_selected(position.unwrap_or(gtk::INVALID_LIST_POSITION));
        if position.is_none() {
            self.selected.replace(None);
        }
        self.updating.set(false);

        if old.rows.is_empty() {
            let head = new.rows.iter().position(|row| row.is_head).unwrap_or(0);
            let flags = gtk::ListScrollFlags::SELECT | gtk::ListScrollFlags::FOCUS;
            self.cause.set(Cause::Startup);
            self.view.scroll_to(head as u32, None, flags, None);
            self.cause.set(Cause::User);
            // GTK may put HEAD at the upper edge. If it is near the top anyway,
            // start at the very top: that also shows what is above HEAD, and
            // new commits only come into view there.
            if head < NEAR_TOP {
                self.restore_scrolling(None);
            }
        } else {
            self.restore_scrolling(anchor);
        }
    }

    /// Selects the next row that matches, starting over at the end.
    /// Returns false if there is none.
    pub fn find(&self, query: &str, direction: Direction, include_current: bool) -> bool {
        let query = query.to_lowercase();
        let snapshot = self.snapshot.borrow().clone();
        let count = snapshot.rows.len();
        let current = match self.selection.selected() {
            gtk::INVALID_LIST_POSITION => None,
            position => Some(position as usize),
        };
        let first = match (current, direction) {
            (None, Direction::Down) => 0,
            (None, Direction::Up) => count.saturating_sub(1),
            (Some(current), _) if include_current => current,
            (Some(current), Direction::Down) => current + 1,
            (Some(current), Direction::Up) => current + count - 1,
        };
        let found = (0..count)
            .map(|step| match direction {
                Direction::Down => (first + step) % count,
                Direction::Up => (first + count - step) % count,
            })
            .find(|&position| snapshot.rows[position].matches(&query));
        if let Some(position) = found {
            // Without FOCUS, so that one can go on typing in the search field.
            let flags = gtk::ListScrollFlags::SELECT;
            self.view.scroll_to(position as u32, None, flags, None);
        }
        found.is_some()
    }

    fn row(&self, position: u32) -> Option<Arc<Row>> {
        self.snapshot.borrow().rows.get(position as usize).cloned()
    }

    fn position(&self, target: &DiffTarget) -> Option<u32> {
        let snapshot = self.snapshot.borrow();
        snapshot.rows.iter().position(|row| is_target(row, target)).map(|position| position as u32)
    }

    /// Keeps the selected row in place when the list gets taller or shorter.
    fn connect_resizing(self: &Rc<Self>) {
        let adjustment = self.widget.vadjustment();
        // GTK reports a new height with `changed`, and a scroll position it
        // has to correct because of it only after that, with `value-changed`.
        let weak = Rc::downgrade(self);
        adjustment.connect_changed(move |adjustment| {
            let Some(list) = weak.upgrade() else { return };
            let page_size = adjustment.page_size();
            if page_size != list.page_size.replace(page_size) {
                list.keep_anchor();
            }
        });
        let weak = Rc::downgrade(self);
        adjustment.connect_value_changed(move |adjustment| {
            if let Some(list) = weak.upgrade()
                && adjustment.page_size() == list.page_size.get()
            {
                list.remember_anchor();
            }
        });
    }

    /// The selected row, or HEAD if nothing is selected.
    fn anchor_row(&self) -> Option<u32> {
        match self.selection.selected() {
            gtk::INVALID_LIST_POSITION => {
                let snapshot = self.snapshot.borrow();
                snapshot.rows.iter().position(|row| row.is_head).map(|position| position as u32)
            }
            position => Some(position),
        }
    }

    fn remember_anchor(&self) {
        let adjustment = self.widget.vadjustment();
        let height = row_height(&adjustment, self.store.n_items());
        let anchor = self.anchor_row().and_then(|position| {
            let offset = position as f64 * height - adjustment.value();
            let visible = offset >= 0.0 && offset + height <= adjustment.page_size();
            visible.then_some(offset)
        });
        self.anchor.set(anchor);
    }

    fn keep_anchor(&self) {
        let (Some(offset), Some(position)) = (self.anchor.get(), self.anchor_row()) else {
            return;
        };
        let adjustment = self.widget.vadjustment();
        let height = row_height(&adjustment, self.store.n_items());
        // If the list got too short for that, the row stays at the lower edge.
        let offset = offset.min(adjustment.page_size() - height).max(0.0);
        adjustment.set_value(position as f64 * height - offset);
    }

    /// The row at the upper edge and how many pixels of it are scrolled out of
    /// view. `None` if the list is scrolled to the very top.
    fn top_row(&self, snapshot: &Snapshot) -> Option<(DiffTarget, f64)> {
        let scrolled = self.widget.vadjustment();
        let height = row_height(&scrolled, snapshot.rows.len() as u32);
        if scrolled.value() < 1.0 || height < 1.0 {
            return None;
        }
        let position = (scrolled.value() / height).floor();
        let row = snapshot.rows.get(position as usize)?;
        Some((row.target(), scrolled.value() - position * height))
    }

    fn restore_scrolling(&self, anchor: Option<(DiffTarget, f64)>) {
        let position = match &anchor {
            // The very top.
            None => Some(0),
            // If that row is gone, GTK's own choice is as good as any.
            Some((target, _)) => self.position(target),
        };
        let Some(position) = position else { return };
        let offset = anchor.map_or(0.0, |(_, offset)| offset);
        let count = self.store.n_items();
        let adjustment = self.widget.vadjustment();
        // GTK only learns the new length of the list during the next layout,
        // so the final position can't be set before that.
        let frames = Cell::new(0);
        self.widget.add_tick_callback(move |_, _| {
            let height = row_height(&adjustment, count);
            adjustment.set_value(position as f64 * height + offset);
            frames.set(frames.get() + 1);
            if frames.get() < 2 { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
        });
    }
}

/// All rows are equally tall.
fn row_height(adjustment: &gtk::Adjustment, rows: u32) -> f64 {
    adjustment.upper() / rows.max(1) as f64
}

/// Like `row.target() == *target`, but without copying every ID.
fn is_target(row: &Row, target: &DiffTarget) -> bool {
    match (&row.kind, target) {
        (RowKind::Commit(commit), DiffTarget::Commit(id)) => commit.id == *id,
        (RowKind::Unstaged, DiffTarget::Unstaged) | (RowKind::Staged, DiffTarget::Staged) => true,
        _ => false,
    }
}

fn graph_column() -> gtk::ColumnViewColumn {
    let factory = factory(GraphCell::default, |cell, row| cell.set_row(Some(row.clone())));
    let column = gtk::ColumnViewColumn::new(Some("Commit"), Some(factory));
    column.set_resizable(true);
    column
}

/// Makes the commit column take up all changes of the window's width.
/// `visible` is the list's horizontal adjustment; its page is the visible part.
/// `columns` starts with the commit column.
fn resize_with_window(columns: &[gtk::ColumnViewColumn; 3], visible: &gtk::Adjustment) {
    let [column, others @ ..] = columns.clone();
    let old_width = Cell::new(0);
    visible.connect_page_size_notify(move |visible| {
        let width = visible.page_size() as i32;
        let commit_width = match old_width.replace(width) {
            0 => width - others.iter().map(|other| other.fixed_width()).sum::<i32>(),
            old => column.fixed_width() + width - old,
        };
        // GTK is in the middle of its layout here, so change it afterwards.
        let column = column.clone();
        glib::idle_add_local_once(move || {
            column.set_fixed_width(commit_width.max(MIN_COMMIT_WIDTH));
        });
    });
}

fn text_column(
    title: &str,
    width: i32,
    text: impl Fn(&Row) -> String + 'static,
) -> gtk::ColumnViewColumn {
    let create = || gtk::Label::builder().xalign(0.0).ellipsize(pango::EllipsizeMode::End).build();
    let factory = factory(create, move |label, row| label.set_text(&text(row)));
    let column = gtk::ColumnViewColumn::new(Some(title), Some(factory));
    column.set_fixed_width(width);
    column.set_resizable(true);
    column
}

/// GTK creates widgets only for the visible rows and reuses them while
/// scrolling: `create` makes a widget, `fill` shows another row in it.
fn factory<W: IsA<gtk::Widget>>(
    create: impl Fn() -> W + 'static,
    fill: impl Fn(&W, &Arc<Row>) + 'static,
) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            item.set_child(Some(&create()));
        }
    });
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let row = item.item().and_downcast::<BoxedAnyObject>();
        let widget = item.child().and_downcast::<W>();
        if let (Some(row), Some(widget)) = (row, widget) {
            fill(&widget, &row.borrow::<Arc<Row>>());
        }
    });
    factory
}
