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
