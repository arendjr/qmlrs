//! System palette and font discovery.
//!
//! The native provider reads KDE's `kdeglobals` (and, when only a color scheme
//! name is present, the corresponding `.colors` file).  Other systems fall back
//! to a neutral light palette.  The web runtime has its own
//! `prefers-color-scheme` fallback in `src/web/runtime.js`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::value::Color;

pub(crate) const PALETTE_ROLES: &[&str] = &[
    "window",
    "windowText",
    "base",
    "alternateBase",
    "toolTipBase",
    "toolTipText",
    "placeholderText",
    "text",
    "button",
    "buttonText",
    "brightText",
    "light",
    "midlight",
    "dark",
    "mid",
    "shadow",
    "highlight",
    "highlightedText",
    "accent",
    "link",
    "linkVisited",
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Palette {
    pub window: Color,
    pub window_text: Color,
    pub base: Color,
    pub alternate_base: Color,
    pub tool_tip_base: Color,
    pub tool_tip_text: Color,
    pub placeholder_text: Color,
    pub text: Color,
    pub button: Color,
    pub button_text: Color,
    pub bright_text: Color,
    pub light: Color,
    pub midlight: Color,
    pub dark: Color,
    pub mid: Color,
    pub shadow: Color,
    pub highlight: Color,
    pub highlighted_text: Color,
    pub accent: Color,
    pub link: Color,
    pub link_visited: Color,
}

impl Palette {
    pub(crate) fn light() -> Self {
        Self {
            window: rgb8(239, 240, 241),
            window_text: rgb8(35, 38, 39),
            base: rgb8(255, 255, 255),
            alternate_base: rgb8(247, 247, 247),
            tool_tip_base: rgb8(247, 247, 247),
            tool_tip_text: rgb8(35, 38, 39),
            placeholder_text: rgb8(128, 128, 128),
            text: rgb8(35, 38, 39),
            button: rgb8(239, 240, 241),
            button_text: rgb8(35, 38, 39),
            bright_text: Color::WHITE,
            light: rgb8(255, 255, 255),
            midlight: rgb8(202, 202, 202),
            dark: rgb8(159, 159, 159),
            mid: rgb8(184, 184, 184),
            shadow: rgb8(118, 118, 118),
            highlight: rgb8(61, 174, 233),
            highlighted_text: Color::WHITE,
            accent: rgb8(61, 174, 233),
            link: rgb8(41, 128, 185),
            link_visited: rgb8(127, 140, 141),
        }
    }

    pub(crate) fn role(&self, name: &str) -> Option<Color> {
        Some(match name {
            "window" => self.window,
            "windowText" => self.window_text,
            "base" => self.base,
            "alternateBase" => self.alternate_base,
            "toolTipBase" => self.tool_tip_base,
            "toolTipText" => self.tool_tip_text,
            "placeholderText" => self.placeholder_text,
            "text" => self.text,
            "button" => self.button,
            "buttonText" => self.button_text,
            "brightText" => self.bright_text,
            "light" => self.light,
            "midlight" => self.midlight,
            "dark" => self.dark,
            "mid" => self.mid,
            "shadow" => self.shadow,
            "highlight" => self.highlight,
            "highlightedText" => self.highlighted_text,
            "accent" => self.accent,
            "link" => self.link,
            "linkVisited" => self.link_visited,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug)]
pub(crate) struct FontSettings {
    pub family: String,
    pub pixel_size: f32,
    pub fixed_family: String,
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            family: "sans-serif".into(),
            pixel_size: 16.0,
            fixed_family: "monospace".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Theme {
    pub palette: Palette,
    pub font: FontSettings,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            palette: Palette::light(),
            font: FontSettings::default(),
        }
    }
}

pub(crate) fn system_theme() -> Theme {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let config_dir = config_base_dir();
        if let Some(path) = kde_config_path() {
            if let Ok(source) = std::fs::read_to_string(&path) {
                return theme_from_kde_source(&source, config_dir.as_deref());
            }
        }
        let font = config_dir
            .as_deref()
            .and_then(font_from_fallback)
            .unwrap_or_default();
        Theme {
            palette: Palette::light(),
            font,
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        Theme::default()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn config_base_dir() -> Option<PathBuf> {
    if let Ok(override_path) = std::env::var("QMLRS_KDE_CONFIG") {
        if !override_path.is_empty() {
            return PathBuf::from(override_path).parent().map(Path::to_path_buf);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg));
        }
    }
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config"))
}

#[cfg(not(target_arch = "wasm32"))]
fn kde_config_path() -> Option<PathBuf> {
    if let Ok(override_path) = std::env::var("QMLRS_KDE_CONFIG") {
        if !override_path.is_empty() {
            return Some(PathBuf::from(override_path));
        }
    }
    config_base_dir()
        .map(|dir| dir.join("kdeglobals"))
        .filter(|path| path.is_file())
}

fn theme_from_kde_source(source: &str, config_dir: Option<&Path>) -> Theme {
    let groups = parse_ini(source);
    let palette = palette_from_groups(&groups)
        .or_else(|| {
            groups
                .get("General")
                .and_then(|general| general.get("ColorScheme"))
                .and_then(|name| load_color_scheme(name, config_dir))
                .and_then(|scheme| palette_from_groups(&parse_ini(&scheme)))
        })
        .unwrap_or_else(Palette::light);
    let font = font_from_groups(&groups)
        .or_else(|| config_dir.and_then(font_from_fallback))
        .unwrap_or_default();
    Theme { palette, font }
}

fn font_from_fallback(config_dir: &Path) -> Option<FontSettings> {
    let read_ini = |relative: &str| -> Option<HashMap<String, HashMap<String, String>>> {
        std::fs::read_to_string(config_dir.join(relative))
            .ok()
            .map(|source| parse_ini(&source))
    };
    if let Some(font) =
        read_ini("kdedefaults/kdeglobals").and_then(|groups| font_from_groups(&groups))
    {
        return Some(font);
    }
    if let Some(font) = read_ini("Trolltech.conf")
        .and_then(|groups| groups.get("qt").and_then(|qt| qt.get("font")).cloned())
        .and_then(|value| parse_font_spec(&value))
        .map(font_settings_from_spec)
    {
        return Some(font);
    }
    if let Ok(source) = std::fs::read_to_string(config_dir.join("xsettingsd/xsettingsd.conf")) {
        for line in source.lines() {
            let line = line.trim();
            if let Some((key, value)) = line.split_once(char::is_whitespace) {
                if key == "Gtk/FontName" {
                    if let Some(spec) = parse_font_spec(value.trim().trim_matches('"')) {
                        return Some(font_settings_from_spec(spec));
                    }
                }
            }
        }
    }
    for relative in ["gtk-3.0/settings.ini", "gtk-4.0/settings.ini"] {
        if let Some(font) = read_ini(relative)
            .and_then(|groups| {
                groups
                    .get("Settings")
                    .and_then(|settings| settings.get("gtk-font-name"))
                    .cloned()
            })
            .and_then(|value| parse_font_spec(&value))
            .map(font_settings_from_spec)
        {
            return Some(font);
        }
    }
    None
}

fn font_settings_from_spec((family, point_size): (String, f32)) -> FontSettings {
    FontSettings {
        family,
        pixel_size: (point_size * logical_dpi() / 72.0).max(1.0),
        fixed_family: "monospace".into(),
    }
}

fn logical_dpi() -> f32 {
    std::env::var("QMLRS_FONT_DPI")
        .ok()
        .and_then(|value| value.trim().parse::<f32>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(96.0)
}

fn parse_font_spec(value: &str) -> Option<(String, f32)> {
    let value = value.trim().trim_matches('"').trim();
    if value.is_empty() {
        return None;
    }
    if let Some((family, rest)) = value.split_once(',') {
        let family = family.trim().trim_matches('"');
        let point_size = rest
            .split(',')
            .next()
            .and_then(|part| part.trim().parse::<f32>().ok());
        if let (false, Some(point_size)) = (family.is_empty(), point_size) {
            if point_size > 0.0 {
                return Some((family.to_string(), point_size));
            }
        }
    }
    // GTK also accepts the "Family 10" form without a comma.
    let value = value.trim();
    let split = value
        .char_indices()
        .rev()
        .find(|(_, ch)| ch.is_whitespace())?;
    let family = value[..split.0].trim();
    let point_size = value[split.0..].trim().parse::<f32>().ok()?;
    if family.is_empty() || point_size <= 0.0 {
        return None;
    }
    Some((family.to_string(), point_size))
}

fn load_color_scheme(name: &str, config_dir: Option<&Path>) -> Option<String> {
    let file_name = format!("{name}.colors");
    let mut directories = Vec::new();
    if let Some(dir) = config_dir {
        directories.push(dir.join("color-schemes"));
    }
    if let Ok(xdg_data) = std::env::var("XDG_DATA_HOME") {
        if !xdg_data.is_empty() {
            directories.push(PathBuf::from(xdg_data).join("color-schemes"));
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        directories.push(
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("color-schemes"),
        );
    }
    directories.push(PathBuf::from("/usr/share/color-schemes"));
    directories
        .into_iter()
        .map(|dir| dir.join(&file_name))
        .find_map(|path| std::fs::read_to_string(path).ok())
}

fn parse_ini(source: &str) -> HashMap<String, HashMap<String, String>> {
    let mut groups: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current: Option<String> = None;
    for raw_line in source.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let header = &line[1..line.len() - 1];
            // KConfig subgroup headers such as `[Colors:Window][Inactive]`
            // describe inactive color groups; only the active group matters.
            if header.contains('[') || header.contains(']') {
                current = None;
            } else {
                current = Some(header.to_string());
            }
            continue;
        }
        let Some(group) = &current else {
            continue;
        };
        if let Some((key, value)) = line.split_once('=') {
            groups
                .entry(group.clone())
                .or_default()
                .insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    groups
}

fn palette_from_groups(groups: &HashMap<String, HashMap<String, String>>) -> Option<Palette> {
    let window = groups.get("Colors:Window")?;
    let view = groups.get("Colors:View").unwrap_or(window);
    let button = groups.get("Colors:Button").unwrap_or(window);
    let selection = groups.get("Colors:Selection").unwrap_or(view);
    let tooltip = groups.get("Colors:Tooltip").unwrap_or(window);

    let color = |group: &HashMap<String, String>, key: &str| -> Option<Color> {
        group.get(key).and_then(|value| parse_kde_color(value))
    };
    let fallback = Palette::light();

    let window_bg = color(window, "BackgroundNormal")?;
    let window_fg = color(window, "ForegroundNormal").unwrap_or(fallback.window_text);
    let view_bg = color(view, "BackgroundNormal").unwrap_or(fallback.base);
    let view_fg = color(view, "ForegroundNormal").unwrap_or(window_fg);
    let button_bg = color(button, "BackgroundNormal").unwrap_or(window_bg);
    let button_fg = color(button, "ForegroundNormal").unwrap_or(window_fg);
    let selection_bg = color(selection, "BackgroundNormal").unwrap_or(fallback.highlight);
    let selection_fg = color(selection, "ForegroundNormal").unwrap_or(Color::WHITE);
    let accent = groups
        .get("General")
        .and_then(|general| general.get("AccentColor"))
        .and_then(|value| parse_kde_color(value))
        .unwrap_or(selection_bg);

    Some(Palette {
        window: window_bg,
        window_text: window_fg,
        base: view_bg,
        alternate_base: color(view, "BackgroundAlternate")
            .unwrap_or_else(|| mix(view_bg, view_fg, 0.06)),
        tool_tip_base: color(tooltip, "BackgroundNormal").unwrap_or(window_bg),
        tool_tip_text: color(tooltip, "ForegroundNormal").unwrap_or(window_fg),
        placeholder_text: color(view, "ForegroundInactive")
            .or_else(|| color(window, "ForegroundInactive"))
            .unwrap_or_else(|| mix(view_bg, view_fg, 0.55)),
        text: view_fg,
        button: button_bg,
        button_text: button_fg,
        bright_text: contrast_text(button_bg),
        light: mix(button_bg, Color::WHITE, 0.5),
        midlight: mix(button_bg, Color::WHITE, 0.25),
        dark: mix(button_bg, Color::BLACK, 0.15),
        mid: mix(button_bg, Color::WHITE, 0.12),
        shadow: mix(button_bg, Color::BLACK, 0.3),
        highlight: selection_bg,
        highlighted_text: selection_fg,
        accent,
        link: color(window, "ForegroundLink").unwrap_or(accent),
        link_visited: color(window, "ForegroundVisited").unwrap_or(accent),
    })
}

fn font_from_groups(groups: &HashMap<String, HashMap<String, String>>) -> Option<FontSettings> {
    let general = groups.get("General")?;
    let (family, point_size) = parse_font_spec(general.get("font")?)?;
    let fixed_family = general
        .get("fixed")
        .and_then(|value| parse_font_spec(value))
        .map(|(family, _)| family)
        .unwrap_or_else(|| "monospace".into());
    Some(FontSettings {
        family,
        pixel_size: (point_size * logical_dpi() / 72.0).max(1.0),
        fixed_family,
    })
}

fn parse_kde_color(value: &str) -> Option<Color> {
    let mut components = value
        .split(',')
        .map(|part| part.trim().parse::<u8>().ok())
        .collect::<Option<Vec<u8>>>()?;
    if components.len() < 3 {
        return None;
    }
    let b = components.pop()?;
    let g = components.pop()?;
    let r = components.pop()?;
    let a = components.pop().unwrap_or(255);
    Some(Color::from_rgba8(r, g, b, a))
}

fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

fn mix(a: Color, b: Color, amount: f32) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    Color::rgba(
        a.r + (b.r - a.r) * amount,
        a.g + (b.g - a.g) * amount,
        a.b + (b.b - a.b) * amount,
        a.a + (b.a - a.a) * amount,
    )
}

fn luminance(color: Color) -> f32 {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
}

fn contrast_text(background: Color) -> Color {
    if luminance(background) < 0.5 {
        Color::WHITE
    } else {
        Color::BLACK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kde_light_and_dark_color_groups() {
        let source = r#"
[Colors:Window]
BackgroundNormal=32,35,38
ForegroundNormal=252,252,252

[Colors:View]
BackgroundNormal=20,22,24
BackgroundAlternate=29,31,34
ForegroundNormal=252,252,252
ForegroundInactive=161,169,177

[Colors:Button]
BackgroundNormal=41,44,48
ForegroundNormal=252,252,252

[Colors:Selection]
BackgroundNormal=108,83,166
ForegroundNormal=255,255,255

[Colors:Tooltip]
BackgroundNormal=41,44,48
ForegroundNormal=252,252,252

[General]
AccentColor=146,110,228
font=Noto Sans,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1
"#;
        let theme = theme_from_kde_source(source, None);
        assert_eq!(theme.palette.window, rgb8(32, 35, 38));
        assert_eq!(theme.palette.window_text, rgb8(252, 252, 252));
        assert_eq!(theme.palette.base, rgb8(20, 22, 24));
        assert_eq!(theme.palette.alternate_base, rgb8(29, 31, 34));
        assert_eq!(theme.palette.button, rgb8(41, 44, 48));
        assert_eq!(theme.palette.highlight, rgb8(108, 83, 166));
        assert_eq!(theme.palette.highlighted_text, Color::WHITE);
        assert_eq!(theme.palette.placeholder_text, rgb8(161, 169, 177));
        assert_eq!(theme.palette.accent, rgb8(146, 110, 228));
        assert!(luminance(theme.palette.window) < 0.5);
        assert_eq!(theme.font.family, "Noto Sans");
        assert!((theme.font.pixel_size - 13.333).abs() < 0.01);
    }

    #[test]
    fn ignores_inactive_subgroup_headers() {
        let source = r#"
[Colors:Window]
BackgroundNormal=239,240,241
ForegroundNormal=35,38,39

[Colors:Window][Inactive]
BackgroundNormal=10,10,10
ForegroundNormal=250,250,250
"#;
        let theme = theme_from_kde_source(source, None);
        assert_eq!(theme.palette.window, rgb8(239, 240, 241));
        assert!(luminance(theme.palette.window) > 0.5);
    }

    #[test]
    fn missing_kde_colors_fall_back_to_the_light_palette() {
        let theme = theme_from_kde_source("[General]\nColorSchemeHash=abc\n", None);
        assert_eq!(theme.palette, Palette::light());
        assert_eq!(theme.font.family, "sans-serif");
    }
}
