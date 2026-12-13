//! Larger or smaller text in the commit list and the diff, as in a browser.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};

/// The sizes Ctrl+Plus and Ctrl+Minus step through, in percent.
const STEPS: [i32; 12] = [50, 67, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];
pub const NORMAL: i32 = 100;

/// The widgets whose text changes size.
pub const CSS_CLASS: &str = "text-size";

thread_local! {
    // GTK runs on one thread only. The CSS applies to every window.
    static PERCENT: Cell<i32> = const { Cell::new(NORMAL) };
    static PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Larger,
    Smaller,
    Normal,
}

pub fn percent() -> i32 {
    PERCENT.get()
}

/// For what is drawn by hand rather than with text: 1.0 at normal size.
pub fn factor() -> f64 {
    f64::from(percent()) / f64::from(NORMAL)
}

/// The size after `change`; at the smallest or largest it stays.
pub fn changed(percent: i32, change: Change) -> i32 {
    match change {
        Change::Larger => STEPS.into_iter().find(|&step| step > percent).unwrap_or(percent),
        Change::Smaller => STEPS.into_iter().rev().find(|&step| step < percent).unwrap_or(percent),
        Change::Normal => NORMAL,
    }
}

/// Sets the size in all windows. Values from the settings file are kept
/// within the steps' range.
pub fn set(percent: i32) {
    let percent = percent.clamp(STEPS[0], STEPS[STEPS.len() - 1]);
    PERCENT.set(percent);
    PROVIDER.with_borrow_mut(|provider| {
        let provider = provider.get_or_insert_with(|| {
            let provider = gtk::CssProvider::new();
            if let Some(display) = gdk::Display::default() {
                // Above the program's own CSS, which leaves the size alone.
                let priority = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1;
                gtk::style_context_add_provider_for_display(&display, &provider, priority);
            }
            provider
        });
        // Relative to the system's font size, which the parent widgets have.
        provider.load_from_string(&format!(".{CSS_CLASS} {{ font-size: {percent}%; }}"));
    });
}

/// How long the size stays on screen after the last change.
const SHOW_FOR: Duration = Duration::from_millis(1200);

/// Shows the size for a moment while it changes, over the middle of the
/// window, as browsers do in their address bar.
pub struct Indicator {
    revealer: gtk::Revealer,
    label: gtk::Label,
    /// Counts the changes: only the timer of the last one hides it.
    shown: Rc<Cell<u64>>,
}

impl Indicator {
    pub fn new() -> Indicator {
        let label = gtk::Label::builder().css_classes(["text-size-indicator"]).build();
        let revealer = gtk::Revealer::builder()
            .child(&label)
            .transition_type(gtk::RevealerTransitionType::Crossfade)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            // Clicks go through to the list or the diff below.
            .can_target(false)
            .build();
        Indicator { revealer, label, shown: Rc::default() }
    }

    /// To be put over the widgets whose text changes size.
    pub fn widget(&self) -> &gtk::Revealer {
        &self.revealer
    }

    pub fn show(&self) {
        self.label.set_text(&format!("{}%", percent()));
        self.revealer.set_reveal_child(true);
        let shown = self.shown.get() + 1;
        self.shown.set(shown);
        let (revealer, counter) = (self.revealer.downgrade(), self.shown.clone());
        glib::timeout_add_local_once(SHOW_FOR, move || {
            if let Some(revealer) = revealer.upgrade()
                && counter.get() == shown
            {
                revealer.set_reveal_child(false);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_like_a_browser() {
        assert_eq!(changed(100, Change::Larger), 110);
        assert_eq!(changed(100, Change::Smaller), 90);
        assert_eq!(changed(300, Change::Larger), 300, "stays at the largest");
        assert_eq!(changed(50, Change::Smaller), 50, "stays at the smallest");
        assert_eq!(changed(250, Change::Normal), 100);
        // A size between the steps, written into the file by hand.
        assert_eq!(changed(105, Change::Larger), 110);
        assert_eq!(changed(105, Change::Smaller), 100);
    }
}
