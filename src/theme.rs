//! NIRU suite colours.
//!
//! NIRUKIT resolves the theme the way every NIRU component does (the theme
//! NIRUWM publishes as `_NIRUWM_THEME`, else `theme` in
//! `~/.config/niruwm/config.toml`, a user theme file, the `[colors]` of
//! `appearance.toml`) and reloads it live. NIRUEDITVIEW derives its own
//! few shades from the five base colours: a faint surface, the selection,
//! and signal colours that suit a light ground.
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: u32,
    pub surface: u32,
    pub foreground: u32,
    pub muted: u32,
    pub border: u32,
    pub accent: u32,
    pub selected: u32,
    pub warning: u32,
    pub error: u32,
    pub success: u32,
}

impl Default for Palette {
    fn default() -> Self {
        from_kit(&nirukit::theme::load_from(Path::new("/nonexistent"), None).palette)
    }
}

impl Palette {
    /// A light theme (Carl Larsson) needs the light icon set.
    pub fn is_light(&self) -> bool {
        luminance(self.background) > 0.5
    }

    /// The accent, lifted towards the text when it is too close to the
    /// ground to mark anything (Noir's grey focus colour).
    pub fn mark(&self) -> u32 {
        if (luminance(self.accent) - luminance(self.background)).abs() < 0.35 {
            blend(self.accent, self.foreground, 0.55)
        } else {
            self.accent
        }
    }
}

pub fn blend(a: u32, b: u32, amount: f32) -> u32 {
    let mix = |x: u32, y: u32| {
        let x = (x & 0xff) as f32;
        let y = (y & 0xff) as f32;
        (x + (y - x) * amount).round().clamp(0.0, 255.0) as u32
    };
    (mix(a >> 16, b >> 16) << 16) | (mix(a >> 8, b >> 8) << 8) | mix(a, b)
}

fn luminance(c: u32) -> f32 {
    nirukit::theme::luminance(c)
}

/// NIRUEDITVIEW's palette from NIRUKIT's. Signal colours the theme does not
/// set (NIRUKIT's defaults) stay NIRUEDITVIEW's own.
pub fn from_kit(k: &nirukit::theme::Palette) -> Palette {
    let (bg, fg, accent) = (k.background, k.foreground, k.accent);
    let own = |c: u32, kit_dark: u32, kit_light: u32, mine: u32| {
        if c == kit_dark || c == kit_light {
            mine
        } else {
            c
        }
    };
    let mut p = Palette {
        background: bg,
        surface: blend(bg, fg, 0.05),
        foreground: fg,
        muted: k.muted,
        border: k.border,
        accent,
        selected: blend(bg, accent, 0.28),
        warning: own(k.warning, 0xd7b36a, 0x8c5c1a, 0xd7b36a),
        error: own(k.error, 0xd77a7a, 0x9b3737, 0xd77a7a),
        success: own(k.success, 0x8fbf7f, 0x2f6f41, 0x8fbf7f),
    };
    if p.is_light() {
        // The built-in signal colours are made for a dark ground.
        if p.warning == 0xd7b36a {
            p.warning = 0x9a6a00;
        }
        if p.error == 0xd77a7a {
            p.error = 0xa02020;
        }
        if p.success == 0x8fbf7f {
            p.success = 0x3a7a2a;
        }
    }
    p
}

/// The font size of the suite (`font_size` in the NIRUWM configuration),
/// in pixels as NIRUEDITVIEW has always used it.
pub fn configured_font_size(base: &Path) -> Option<f32> {
    let v = std::fs::read_to_string(base.join("niruwm/config.toml"))
        .ok()?
        .parse::<toml::Value>()
        .ok()?;
    let size = v.get("font_size")?;
    size.as_float()
        .or_else(|| size.as_integer().map(|i| i as f32 as f64))
        .map(|f| f as f32)
        .filter(|f| (8.0..=40.0).contains(f))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pal(name: &str) -> Palette {
        from_kit(&nirukit::theme::load_from(Path::new("/nonexistent"), Some(name)).palette)
    }

    #[test]
    fn builtin_themes_keep_their_colours_and_carl_larsson_is_light() {
        let n = pal("niru-nord");
        assert_eq!(n.background, 0x2e3440);
        assert_eq!(n.accent, 0x88c0d0);
        assert_eq!(n.surface, blend(0x2e3440, 0xeceff4, 0.05));
        assert_eq!(n.selected, blend(0x2e3440, 0x88c0d0, 0.28));
        assert_eq!(
            (n.warning, n.error, n.success),
            (0xd7b36a, 0xd77a7a, 0x8fbf7f)
        );
        let c = pal("niru-carl-larsson");
        assert!(c.is_light());
        assert_eq!(
            (c.warning, c.error, c.success),
            (0x9a6a00, 0xa02020, 0x3a7a2a)
        );
        assert!(!pal("niru-noir").is_light());
        assert_eq!(Palette::default(), pal("niru-noir"));
    }

    #[test]
    fn a_user_theme_file_wins_over_the_builtin_palette() {
        let dir = std::env::temp_dir().join(format!("nirueditview-theme-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("niruwm/themes")).unwrap();
        std::fs::write(
            dir.join("niruwm/themes/mine.toml"),
            "[colors]\nbackground = \"101010\"\naccent = \"#ff8800\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("niruwm/config.toml"), "font_size = 15\n").unwrap();
        let p = from_kit(&nirukit::theme::load_from(&dir, Some("mine")).palette);
        assert_eq!(p.background, 0x101010);
        assert_eq!(p.accent, 0xff8800);
        assert_eq!(configured_font_size(&dir), Some(15.0));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
