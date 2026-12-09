//! Light or dark: as the system says, or as chosen with the button.

use gtk::glib;
use gtk::prelude::*;

/// Since GTK 4.20 the system's choice comes in here. The program is built
/// against older versions too, so it is looked up by name.
const COLOR_SCHEME: &str = "gtk-interface-color-scheme";
const LIGHT: i32 = 1;
const DARK: i32 = 2;

/// Whether the interface is dark at the moment.
pub fn is_dark() -> bool {
    let Some(settings) = gtk::Settings::default() else { return false };
    settings.is_gtk_application_prefer_dark_theme()
        || settings.gtk_theme_name().is_some_and(|name| name.ends_with("-dark"))
        || color_scheme(&settings) == Some(DARK)
}

/// Overrides the system's choice until the program ends.
pub fn set_dark(dark: bool) {
    let Some(settings) = gtk::Settings::default() else { return };
    let value = settings.find_property(COLOR_SCHEME).and_then(|spec| {
        glib::EnumClass::with_type(spec.value_type())?.to_value(if dark { DARK } else { LIGHT })
    });
    match value {
        Some(value) => settings.set_property_from_value(COLOR_SCHEME, &value),
        // Newer versions warn about this older setting, so only for older ones.
        None => settings.set_gtk_application_prefer_dark_theme(dark),
    }
}

fn color_scheme(settings: &gtk::Settings) -> Option<i32> {
    settings.find_property(COLOR_SCHEME)?;
    settings.property_value(COLOR_SCHEME).transform::<i32>().ok()?.get().ok()
}

/// Windows draws the title bar itself. This makes it orange like the header
/// on other systems, and dark when the window is dark, now and whenever GTK
/// switches between light and dark.
#[cfg(windows)]
pub fn follow_in_title_bar(window: &gtk::Window) {
    use std::cell::Cell;
    use std::rc::Rc;

    // What the title bar was last set to: Windows is only called when that
    // changes, since every call makes it redraw the window frame.
    let applied = Rc::new(Cell::new(None));
    let for_realize = applied.clone();
    window.connect_realize(move |window| {
        // A new window starts light.
        for_realize.set(None);
        update_title_bar(window, &for_realize);
    });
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

#[cfg(windows)]
fn update_title_bar(window: &gtk::Window, applied: &std::cell::Cell<Option<bool>>) {
    let dark = is_dark();
    if applied.get() != Some(dark) && set_title_bar(window, dark) {
        applied.set(Some(dark));
    }
}

/// Other systems leave the title bar to GTK, which follows the theme.
#[cfg(not(windows))]
pub fn follow_in_title_bar(_window: &gtk::Window) {}

#[cfg(windows)]
/// Returns false if the window has no title bar yet.
fn set_title_bar(window: &gtk::Window, dark: bool) -> bool {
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
    // Each attribute is a 32-bit number; colours are written 0x00BBGGRR.
    // Windows 10 ignores the colours and keeps its own.
    for (attribute, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(dark)),
        (DWMWA_CAPTION_COLOR, 0x00_00_4c_f7), // #f74c00, as in the CSS
        (DWMWA_TEXT_COLOR, 0x00_ff_ff_ff),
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
    // The orange crab can't be seen on the orange title bar, so leave it out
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
