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

/// Windows draws the title bar itself, and only dark when asked to. This
/// asks for it now and whenever GTK switches between light and dark.
#[cfg(windows)]
pub fn follow_in_title_bar(window: &gtk::Window) {
    window.connect_realize(set_title_bar);
    if let Some(settings) = gtk::Settings::default() {
        let window = window.downgrade();
        settings.connect_notify_local(None, move |_, _| {
            if let Some(window) = window.upgrade() {
                set_title_bar(&window);
            }
        });
    }
}

/// Other systems leave the title bar to GTK, which follows the theme.
#[cfg(not(windows))]
pub fn follow_in_title_bar(_window: &gtk::Window) {}

#[cfg(windows)]
fn set_title_bar(window: &gtk::Window) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    // Only there once the window is realized.
    let Some(surface) = window.surface().and_downcast::<gdk_win32::Win32Surface>() else {
        return;
    };
    let dark = i32::from(is_dark());
    // SAFETY: the handle belongs to a live window, and the attribute takes a
    // 32-bit BOOL, whose address and size are passed.
    unsafe {
        DwmSetWindowAttribute(
            surface.handle().0,
            DWMWA_USE_IMMERSIVE_DARK_MODE as _,
            (&raw const dark).cast(),
            size_of::<i32>() as u32,
        );
    }
}
