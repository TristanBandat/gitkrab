//! The color of the header, the selection and the divider: Ferris's orange,
//! or another one chosen for the repository, to tell windows apart.

use std::cell::{Cell, RefCell};

use gtk::gdk;

/// Ferris's orange, as in the icon.
pub const DEFAULT: Color = Color(0xf7, 0x4c, 0x00);

/// The colors offered in the menu, the default first.
pub const CHOICES: [(Color, &str); 10] = [
    (DEFAULT, "Orange"),
    (Color(0xc0, 0x1c, 0x28), "Red"),
    (Color(0xe0, 0x1b, 0x84), "Pink"),
    (Color(0x81, 0x3d, 0x9c), "Purple"),
    (Color(0x1c, 0x71, 0xd8), "Blue"),
    (Color(0x00, 0x8b, 0x8b), "Teal"),
    (Color(0x26, 0xa2, 0x69), "Green"),
    (Color(0xf5, 0xc2, 0x11), "Yellow"),
    (Color(0x86, 0x5e, 0x3c), "Brown"),
    (Color(0x5e, 0x5c, 0x64), "Grey"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    /// Reads `#rrggbb` and anything else CSS understands, such as `teal`.
    pub fn parse(text: &str) -> Option<Color> {
        let rgba = gdk::RGBA::parse(text).ok()?;
        Some(Color::from_rgba(&rgba))
    }

    pub fn from_rgba(rgba: &gdk::RGBA) -> Color {
        let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        Color(byte(rgba.red()), byte(rgba.green()), byte(rgba.blue()))
    }

    pub fn to_rgba(self) -> gdk::RGBA {
        let Color(r, g, b) = self;
        gdk::RGBA::new(f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0, 1.0)
    }

    /// `#rrggbb`, as written into the settings and the CSS.
    pub fn hex(self) -> String {
        let Color(r, g, b) = self;
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// For text in this color, which must be a little darker to stand out.
    pub fn darker(self) -> Color {
        let darken = |value: u8| (f32::from(value) * 0.88).round() as u8;
        Color(darken(self.0), darken(self.1), darken(self.2))
    }

    /// White on dark colors, black on light ones such as yellow.
    pub fn text(self) -> Color {
        // Relative luminance, as in the WCAG. The limit keeps white on the
        // orange, as it always was.
        let linear = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
        };
        let luminance = 0.2126 * linear(self.0) + 0.7152 * linear(self.1) + 0.0722 * linear(self.2);
        if luminance > 0.4 { Color(0, 0, 0) } else { Color(0xff, 0xff, 0xff) }
    }
}

thread_local! {
    // GTK runs on one thread only. The CSS applies to every window, and each
    // process shows one repository.
    static CURRENT: Cell<Color> = const { Cell::new(DEFAULT) };
    static DARK: Cell<bool> = const { Cell::new(false) };
    static PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

pub fn current() -> Color {
    CURRENT.get()
}

/// Colors all windows. Must be called before the program's own CSS is
/// loaded, which uses the colors defined here.
pub fn set(color: Color) {
    CURRENT.set(color);
    reload();
}

/// The title and the icons on the header are dark in dark mode.
pub fn set_dark(dark: bool) {
    DARK.set(dark);
    reload();
}

fn reload() {
    PROVIDER.with_borrow_mut(|provider| {
        let provider = provider.get_or_insert_with(|| {
            let provider = gtk::CssProvider::new();
            if let Some(display) = gdk::Display::default() {
                let priority = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;
                gtk::style_context_add_provider_for_display(&display, &provider, priority);
            }
            provider
        });
        let dark = DARK.get();
        let mut css = css(CURRENT.get(), dark);
        if dark {
            css.push_str(DARK_SEARCH);
        }
        provider.load_from_string(&css);
    });
}

/// In dark mode the search field on the header takes the header's color,
/// with dark text and icon, instead of the theme's dark grey.
const DARK_SEARCH: &str = "
    headerbar entry.search, .toolbar entry.search {
        background: @gitkrab_accent;
        color: @gitkrab_header_fg;
        box-shadow: inset 0 0 0 1px alpha(black, 0.35);
        outline: none;
    }
    headerbar entry.search:focus-within, .toolbar entry.search:focus-within {
        box-shadow: inset 0 0 0 2px alpha(black, 0.6);
    }
    headerbar entry.search > image, .toolbar entry.search > image {
        color: @gitkrab_header_fg;
        opacity: 1;
    }
    headerbar entry.search > text > placeholder, .toolbar entry.search > text > placeholder {
        color: alpha(black, 0.55);
    }
";

/// Instead of GTK's blue.
fn css(color: Color, dark: bool) -> String {
    format!(
        "@define-color gitkrab_accent {};\n\
         @define-color gitkrab_accent_text {};\n\
         @define-color gitkrab_header_fg {};\n\
         @define-color accent_bg_color @gitkrab_accent;\n\
         @define-color accent_fg_color @gitkrab_accent_text;\n\
         @define-color accent_color {};\n\
         @define-color theme_selected_bg_color @gitkrab_accent;\n",
        color.hex(),
        color.text().hex(),
        header_fg(color, dark),
        color.darker().hex(),
    )
}

/// The title and the icons on the header: dark in dark mode, otherwise white
/// or black to stand out from the color.
fn header_fg(color: Color, dark: bool) -> String {
    if dark { "alpha(black, 0.8)".to_string() } else { color.text().hex() }
}

/// The same as `header_fg`, for the title bar Windows draws: it takes no
/// transparency, so 80% black is mixed into the color here.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn title_fg(color: Color, dark: bool) -> Color {
    if dark {
        let dim = |value: u8| (f32::from(value) * 0.2).round() as u8;
        Color(dim(color.0), dim(color.1), dim(color.2))
    } else {
        color.text()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_title_bar_text_in_dark_mode() {
        let teal = Color(0x00, 0x88, 0x88);
        assert_eq!(title_fg(teal, true), Color(0x00, 0x1b, 0x1b));
        assert_eq!(title_fg(teal, false), Color(0xff, 0xff, 0xff));
    }

    #[test]
    fn white_or_black_text() {
        let white = Color(0xff, 0xff, 0xff);
        let black = Color(0, 0, 0);
        assert_eq!(DEFAULT.text(), white, "white on the orange, as always");
        for (color, name) in CHOICES {
            let expected = if name == "Yellow" { black } else { white };
            assert_eq!(color.text(), expected, "{name}");
        }
        assert_eq!(Color(0xf0, 0xf0, 0xf0).text(), black);
    }

    #[test]
    fn darker_like_the_old_accent() {
        assert_eq!(DEFAULT.darker().hex(), "#d94300");
    }

    #[test]
    fn dark_header_in_dark_mode() {
        assert_eq!(header_fg(DEFAULT, false), "#ffffff");
        assert_eq!(header_fg(DEFAULT, true), "alpha(black, 0.8)");
        assert!(css(DEFAULT, true).contains("@define-color gitkrab_header_fg alpha(black, 0.8);"));
    }

    #[test]
    fn writes_hex() {
        assert_eq!(DEFAULT.hex(), "#f74c00");
        assert_eq!(Color(1, 2, 255).hex(), "#0102ff");
    }
}
