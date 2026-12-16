//! Light or dark: as the system says, or as chosen with the button.

use std::path::PathBuf;

#[cfg(windows)]
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::ui::accent;

/// Since GTK 4.20 the system's choice comes in here. The program is built
/// against older versions too, so it is looked up by name.
const COLOR_SCHEME: &str = "gtk-interface-color-scheme";
const LIGHT: i32 = 1;
const DARK: i32 = 2;

/// Whether the interface is dark at the moment.
pub fn is_dark() -> bool {
    let Some(settings) = gtk::Settings::default() else { return false };
    // With a pair of themes, the name decides; see `set_dark`.
    if let Some(name) = settings.gtk_theme_name()
        && let Some(pair) = installed_pair(&name)
    {
        return name == pair.dark;
    }
    settings.is_gtk_application_prefer_dark_theme()
        || settings.gtk_theme_name().is_some_and(|name| name.ends_with("-dark"))
        || color_scheme(&settings) == Some(DARK)
}

/// Overrides the system's choice until the program ends.
pub fn set_dark(dark: bool) {
    let Some(settings) = gtk::Settings::default() else { return };
    // Themes like Ubuntu's Yaru come as a light and a dark theme. Switching
    // the colour scheme makes GTK 4.22 reload such a theme without its
    // built-in files, which leaves the window without any style (#41).
    // Switching between the two themes, as Ubuntu's settings do, works.
    if let Some(name) = settings.gtk_theme_name()
        && let Some(pair) = installed_pair(&name)
    {
        settings.set_gtk_theme_name(Some(if dark { &pair.dark } else { &pair.light }));
        return;
    }
    let value = settings.find_property(COLOR_SCHEME).and_then(|spec| {
        glib::EnumClass::with_type(spec.value_type())?.to_value(if dark { DARK } else { LIGHT })
    });
    match value {
        Some(value) => settings.set_property_from_value(COLOR_SCHEME, &value),
        // Newer versions warn about this older setting, so only for older ones.
        None => settings.set_gtk_application_prefer_dark_theme(dark),
    }
}

/// A theme installed in a light and a dark version, such as `Yaru-olive`
/// and `Yaru-olive-dark`.
#[derive(Debug, PartialEq, Eq)]
struct Pair {
    light: String,
    dark: String,
}

/// The pair that `name` belongs to, if both are installed.
fn installed_pair(name: &str) -> Option<Pair> {
    pair_in(name, &theme_dirs())
}

fn pair_in(name: &str, dirs: &[PathBuf]) -> Option<Pair> {
    let light = name.strip_suffix("-dark").unwrap_or(name).to_string();
    let pair = Pair { dark: format!("{light}-dark"), light };
    let installed =
        |theme: &str| dirs.iter().any(|dir| dir.join(theme).join("gtk-4.0/gtk.css").is_file());
    (installed(&pair.light) && installed(&pair.dark)).then_some(pair)
}

/// Where GTK looks for themes.
fn theme_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![glib::user_data_dir().join("themes"), glib::home_dir().join(".themes")];
    dirs.extend(glib::system_data_dirs().iter().map(|dir: &PathBuf| dir.join("themes")));
    dirs
}

fn color_scheme(settings: &gtk::Settings) -> Option<i32> {
    settings.find_property(COLOR_SCHEME)?;
    settings.property_value(COLOR_SCHEME).transform::<i32>().ok()?.get().ok()
}

/// Windows draws the title bar itself. This gives it the color of the header
/// on other systems, and makes it dark when the window is dark, now and
/// whenever GTK switches between light and dark. For every window, also those
/// GTK opens by itself, such as the color dialog.
#[cfg(windows)]
pub fn follow_in_title_bars() {
    thread_local! {
        static FOLLOWING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if FOLLOWING.replace(true) {
        return;
    }
    let windows = gtk::Window::toplevels();
    let follow_from = |windows: &gio::ListModel, start: u32, count: u32| {
        for index in start..start + count {
            if let Some(window) = windows.item(index).and_downcast::<gtk::Window>() {
                follow_in_title_bar(&window);
            }
        }
    };
    follow_from(&windows, 0, windows.n_items());
    windows.connect_items_changed(move |windows, position, _removed, added| {
        follow_from(windows, position, added);
    });
}

/// After the color was changed: GTK redraws the rest of the windows itself.
#[cfg(windows)]
pub fn refresh_title_bars() {
    for window in gtk::Window::list_toplevels() {
        if let Ok(window) = window.downcast::<gtk::Window>() {
            set_title_bar(&window, is_dark(), accent::current());
        }
    }
}

#[cfg(windows)]
fn follow_in_title_bar(window: &gtk::Window) {
    use std::cell::Cell;
    use std::rc::Rc;

    // What the title bar was last set to: Windows is only called when that
    // changes, since every call makes it redraw the window frame.
    let applied: Rc<Applied> = Rc::new(Cell::new(None));
    let for_realize = applied.clone();
    window.connect_realize(move |window| {
        fill_frame(window);
        // A new window starts light.
        for_realize.set(None);
        update_title_bar(window, &for_realize);
    });
    if window.is_realized() {
        fill_frame(window);
        update_title_bar(window, &applied);
    }
    let Some(settings) = gtk::Settings::default() else { return };
    let window = window.downgrade();
    let update = move |_: &gtk::Settings, _: &glib::ParamSpec| {
        if let Some(window) = window.upgrade() {
            update_title_bar(&window, &applied);
        }
    };
    // Only the settings that decide between light and dark, not every one.
    for name in ["gtk-application-prefer-dark-theme", "gtk-theme-name", COLOR_SCHEME] {
        if settings.find_property(name).is_some() {
            settings.connect_notify_local(Some(name), update.clone());
        }
    }
}

/// What a title bar was last set to: light or dark, and its color.
#[cfg(windows)]
type Applied = std::cell::Cell<Option<(bool, accent::Color)>>;

/// GTK's color dialog centers itself in its window, so it keeps its size
/// when Windows' own frame is made larger, and the rest of the window stays
/// unpainted and see-through (#62).
#[cfg(windows)]
fn fill_frame(window: &gtk::Window) {
    window.set_halign(gtk::Align::Fill);
    window.set_valign(gtk::Align::Fill);
}

#[cfg(windows)]
fn update_title_bar(window: &gtk::Window, applied: &Applied) {
    let wanted = (is_dark(), accent::current());
    if applied.get() != Some(wanted) && set_title_bar(window, wanted.0, wanted.1) {
        applied.set(Some(wanted));
    }
}

/// Other systems leave the title bar to GTK, which follows the theme.
#[cfg(not(windows))]
pub fn follow_in_title_bars() {}

#[cfg(not(windows))]
pub fn refresh_title_bars() {}

/// Windows wants colors as 0x00BBGGRR.
#[cfg_attr(not(windows), allow(dead_code))]
fn colorref(color: accent::Color) -> u32 {
    let accent::Color(r, g, b) = color;
    u32::from(b) << 16 | u32::from(g) << 8 | u32::from(r)
}

#[cfg(windows)]
/// Returns false if the window has no title bar yet.
fn set_title_bar(window: &gtk::Window, dark: bool, color: accent::Color) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::UI::Controls::{
        SetWindowThemeAttribute, WTA_NONCLIENT, WTA_OPTIONS, WTNCA_NODRAWICON,
    };
    // Only there once the window is realized.
    let Some(surface) = window.surface().and_downcast::<gdk_win32::Win32Surface>() else {
        return false;
    };
    let window = surface.handle().0;
    let text = accent::title_fg(color, dark);
    // The buttons follow the dark mode setting: white in it, otherwise black.
    // Make them match the title.
    let light_buttons = text.text() == accent::Color(0, 0, 0);
    // Each attribute is a 32-bit number. Windows 10 ignores the colours and
    // keeps its own.
    for (attribute, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(light_buttons)),
        (DWMWA_CAPTION_COLOR, colorref(color)),
        (DWMWA_TEXT_COLOR, colorref(text)),
    ] {
        // SAFETY: the handle belongs to a live window, and the value's address
        // and size are passed.
        unsafe {
            DwmSetWindowAttribute(
                window,
                attribute as _,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            );
        }
    }
    // The orange crab can't be seen on an orange title bar, so leave it out
    // there. The taskbar and Alt+Tab still show it, and clicking where it was
    // still opens the window menu.
    let options = WTA_OPTIONS { dwFlags: WTNCA_NODRAWICON, dwMask: WTNCA_NODRAWICON };
    // SAFETY: as above.
    unsafe {
        SetWindowThemeAttribute(
            window,
            WTA_NONCLIENT,
            (&raw const options).cast(),
            size_of::<WTA_OPTIONS>() as u32,
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn install(dir: &Path, theme: &str) {
        let path = dir.join(theme).join("gtk-4.0");
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("gtk.css"), "").unwrap();
    }

    #[test]
    fn colors_for_windows() {
        assert_eq!(colorref(accent::DEFAULT), 0x00_00_4c_f7);
        assert_eq!(colorref(accent::Color(0xff, 0xff, 0xff)), 0x00_ff_ff_ff);
    }

    #[test]
    fn finds_light_and_dark_themes() {
        let (user, system) = (tempfile::TempDir::new().unwrap(), tempfile::TempDir::new().unwrap());
        let dirs = [user.path().to_path_buf(), system.path().to_path_buf()];
        install(system.path(), "Yaru-olive");
        install(system.path(), "Yaru-olive-dark");
        let pair = Pair { light: "Yaru-olive".into(), dark: "Yaru-olive-dark".into() };
        assert_eq!(pair_in("Yaru-olive", &dirs), Some(pair));
        assert_eq!(pair_in("Yaru-olive-dark", &dirs).unwrap().light, "Yaru-olive");

        install(user.path(), "Mine");
        assert_eq!(pair_in("Mine", &dirs), None, "only a light version");
        install(system.path(), "Mine-dark");
        assert!(pair_in("Mine-dark", &dirs).is_some(), "in different folders");
        // Built into GTK, so not in any folder; switching its colour scheme works.
        assert_eq!(pair_in("Adwaita", &dirs), None);
    }
}
