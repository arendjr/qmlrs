//! Font system configuration and glyph rasterization.
//!
//! cosmic-text is used for shaping and layout, but its built-in `SwashCache`
//! hardcodes hinted grayscale rasterization.  This module builds a font
//! database with KDE-matching generic families and rasterizes glyphs with
//! settings derived from the desktop's font configuration.

use std::collections::HashMap;
use std::path::PathBuf;

use cosmic_text::fontdb::{self, Family};
use cosmic_text::{CacheKey, CacheKeyFlags, FontSystem};
use swash::scale::image::{Content, Image as SwashImage};
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Angle, Format, Transform, Vector};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HintStyle {
    None,
    Slight,
    Medium,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubpixelOrder {
    None,
    Rgb,
    Bgr,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RasterSettings {
    pub hinting: bool,
    pub hint_style: HintStyle,
    pub antialias: bool,
    pub subpixel: SubpixelOrder,
    pub gamma: f32,
}

impl Default for RasterSettings {
    fn default() -> Self {
        Self {
            hinting: true,
            hint_style: HintStyle::Slight,
            antialias: true,
            subpixel: SubpixelOrder::None,
            gamma: 1.0,
        }
    }
}

impl RasterSettings {
    pub fn hinting_enabled(&self) -> bool {
        self.hinting && self.hint_style != HintStyle::None
    }

    pub fn swash_format(&self) -> Format {
        match self.subpixel {
            SubpixelOrder::None => Format::Alpha,
            SubpixelOrder::Rgb => Format::Subpixel,
            SubpixelOrder::Bgr => Format::subpixel_bgra(),
        }
    }
}

pub(crate) fn system_raster_settings() -> RasterSettings {
    let mut settings = RasterSettings::default();
    #[cfg(not(target_arch = "wasm32"))]
    {
        // System fontconfig rules first, in the same order fontconfig
        // includes them: main config, conf.d, local overrides, then user files.
        for path in fontconfig_paths() {
            if let Ok(source) = std::fs::read_to_string(&path) {
                apply_fontconfig_settings(&mut settings, &source);
            }
        }
        // XSETTINGS and GTK settings can also carry the font rendering choices.
        for config_dir in config_base_dirs() {
            if let Ok(source) =
                std::fs::read_to_string(config_dir.join("xsettingsd/xsettingsd.conf"))
            {
                apply_xsettings(&mut settings, &source);
            }
            for relative in ["gtk-3.0/settings.ini", "gtk-4.0/settings.ini"] {
                if let Ok(source) = std::fs::read_to_string(config_dir.join(relative)) {
                    apply_gtk_settings(&mut settings, &source);
                }
            }
        }
    }
    apply_env_overrides(&mut settings);
    settings
}

fn config_base_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            dirs.push(PathBuf::from(xdg));
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        let default = home.join(".config");
        if !dirs.contains(&default) {
            dirs.push(default);
        }
    }
    dirs
}

fn fontconfig_paths() -> Vec<PathBuf> {
    let mut paths = vec![PathBuf::from("/etc/fonts/fonts.conf")];
    if let Ok(conf_dir) = std::fs::read_dir("/etc/fonts/conf.d") {
        let mut confs: Vec<PathBuf> = conf_dir
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "conf"))
            .collect();
        confs.sort();
        paths.extend(confs);
    }
    paths.push(PathBuf::from("/etc/fonts/local.conf"));
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            paths.push(PathBuf::from(xdg).join("fontconfig/fonts.conf"));
        }
    } else if let Some(home) = std::env::var_os("HOME") {
        paths.push(PathBuf::from(&home).join(".config/fontconfig/fonts.conf"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        paths.push(PathBuf::from(home).join(".fonts.conf"));
    }
    paths
}

fn apply_env_overrides(settings: &mut RasterSettings) {
    if let Ok(value) = std::env::var("QMLRS_TEXT_HINTING") {
        if let Some(style) = parse_hint_style(&value) {
            settings.hint_style = style;
            settings.hinting = style != HintStyle::None;
        }
    }
    if let Ok(value) = std::env::var("QMLRS_TEXT_SUBPIXEL") {
        if let Some(order) = parse_rgba(&value) {
            settings.subpixel = order;
        }
    }
    if let Ok(value) = std::env::var("QMLRS_TEXT_GAMMA") {
        if let Ok(gamma) = value.trim().parse::<f32>() {
            if gamma.is_finite() && gamma > 0.0 {
                settings.gamma = gamma;
            }
        }
    }
    if let Ok(value) = std::env::var("QMLRS_TEXT_ANTIALIAS") {
        if let Some(antialias) = parse_bool(&value) {
            settings.antialias = antialias;
        }
    }
}

fn apply_fontconfig_settings(settings: &mut RasterSettings, source: &str) {
    if let Some(value) = fontconfig_edit_value(source, "hinting") {
        if let Some(hinting) = parse_bool(value) {
            settings.hinting = hinting;
        }
    }
    if let Some(value) = fontconfig_edit_value(source, "hintstyle") {
        if let Some(style) = parse_hint_style(value) {
            settings.hint_style = style;
        }
    }
    if let Some(value) = fontconfig_edit_value(source, "antialias") {
        if let Some(antialias) = parse_bool(value) {
            settings.antialias = antialias;
        }
    }
    if let Some(value) = fontconfig_edit_value(source, "rgba") {
        if let Some(order) = parse_rgba(value) {
            settings.subpixel = order;
        }
    }
}

fn apply_xsettings(settings: &mut RasterSettings, source: &str) {
    for line in source.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        match key {
            "Xft/Hinting" => {
                if let Some(hinting) = parse_bool(value) {
                    settings.hinting = hinting;
                }
            }
            "Xft/HintStyle" => {
                if let Some(style) = parse_hint_style(value) {
                    settings.hint_style = style;
                }
            }
            "Xft/Antialias" => {
                if let Some(antialias) = parse_bool(value) {
                    settings.antialias = antialias;
                }
            }
            "Xft/RGBA" => {
                if let Some(order) = parse_rgba(value) {
                    settings.subpixel = order;
                }
            }
            _ => {}
        }
    }
}

fn apply_gtk_settings(settings: &mut RasterSettings, source: &str) {
    for line in source.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        match key.trim() {
            "gtk-xft-hinting" => {
                if let Some(hinting) = parse_bool(value) {
                    settings.hinting = hinting;
                }
            }
            "gtk-xft-hintstyle" => {
                if let Some(style) = parse_hint_style(value) {
                    settings.hint_style = style;
                }
            }
            "gtk-xft-antialias" => {
                if let Some(antialias) = parse_bool(value) {
                    settings.antialias = antialias;
                }
            }
            "gtk-xft-rgba" => {
                if let Some(order) = parse_rgba(value) {
                    settings.subpixel = order;
                }
            }
            _ => {}
        }
    }
}

fn fontconfig_edit_value<'a>(source: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("name=\"{key}\"");
    let mut from = 0usize;
    let mut result = None;
    while let Some(offset) = source[from..].find(&needle) {
        let start = from + offset + needle.len();
        let rest = &source[start..];
        let end = rest
            .find("</edit>")
            .map(|index| index.min(512))
            .unwrap_or_else(|| rest.len().min(512));
        if let Some(value) = extract_xml_value(&rest[..end]) {
            result = Some(value);
        }
        from = start;
    }
    result
}

fn extract_xml_value(block: &str) -> Option<&str> {
    for tag in ["const", "bool", "double", "int"] {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        if let Some(start) = block.find(&open) {
            let value_start = start + open.len();
            if let Some(end) = block[value_start..].find(&close) {
                return Some(block[value_start..value_start + end].trim());
            }
        }
    }
    None
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_hint_style(value: &str) -> Option<HintStyle> {
    match value.trim().to_ascii_lowercase().as_str() {
        "hintnone" | "none" => Some(HintStyle::None),
        "hintslight" | "slight" => Some(HintStyle::Slight),
        "hintmedium" | "medium" => Some(HintStyle::Medium),
        "hintfull" | "full" => Some(HintStyle::Full),
        _ => None,
    }
}

fn parse_rgba(value: &str) -> Option<SubpixelOrder> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" | "vrgb" | "vbgr" => Some(SubpixelOrder::None),
        "rgb" => Some(SubpixelOrder::Rgb),
        "bgr" => Some(SubpixelOrder::Bgr),
        _ => None,
    }
}

/// Builds a cosmic-text font system with generic families resolved to the
/// desktop's configured UI fonts instead of cosmic-text's hardcoded defaults.
pub(crate) fn new_font_system() -> FontSystem {
    let theme = crate::theme::system_theme();
    let mut db = fontdb::Database::new();
    db.load_system_fonts();

    let sans = resolve_family(
        &db,
        &theme.font.family,
        Family::SansSerif,
        &[
            "Noto Sans",
            "DejaVu Sans",
            "Liberation Sans",
            "Open Sans",
            "Arial",
        ],
    );
    db.set_sans_serif_family(sans);

    let current_serif = db.family_name(&Family::Serif).to_string();
    let serif = resolve_family(
        &db,
        &current_serif,
        Family::Serif,
        &[
            "Noto Serif",
            "DejaVu Serif",
            "Liberation Serif",
            "Times New Roman",
        ],
    );
    db.set_serif_family(serif);

    let fixed = resolve_family(
        &db,
        &theme.font.fixed_family,
        Family::Monospace,
        &[
            "Noto Sans Mono",
            "DejaVu Sans Mono",
            "Liberation Mono",
            "Courier New",
        ],
    );
    db.set_monospace_family(fixed);

    FontSystem::new_with_locale_and_db(locale(), db)
}

fn locale() -> String {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            let value = value.trim();
            if !value.is_empty() && value != "C" && value != "POSIX" {
                let value = value.split('.').next().unwrap_or(value);
                let value = value.split('@').next().unwrap_or(value);
                return value.replace('_', "-");
            }
        }
    }
    "en-US".into()
}

fn resolve_family(
    db: &fontdb::Database,
    preferred: &str,
    generic: Family<'_>,
    candidates: &[&str],
) -> String {
    let current = db.family_name(&generic).to_string();
    for candidate in std::iter::once(preferred)
        .chain(std::iter::once(current.as_str()))
        .chain(candidates.iter().copied())
    {
        let candidate = candidate.trim();
        if candidate.is_empty()
            || matches!(
                candidate.to_ascii_lowercase().as_str(),
                "serif" | "sans-serif" | "monospace" | "cursive" | "fantasy"
            )
        {
            continue;
        }
        if family_exists(db, candidate) {
            return candidate.to_string();
        }
    }
    if family_exists(db, &current) {
        current
    } else {
        preferred.to_string()
    }
}

fn family_exists(db: &fontdb::Database, name: &str) -> bool {
    db.faces().any(|face| {
        face.families
            .iter()
            .any(|(family, _)| family.eq_ignore_ascii_case(name))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RasterKind {
    Mask,
    SubpixelMask,
    Color,
}

pub(crate) struct RasterGlyph {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub kind: RasterKind,
    pub data: Vec<u8>,
}

pub(crate) struct GlyphRasterizer {
    context: ScaleContext,
    settings: RasterSettings,
    cache: HashMap<CacheKey, Option<RasterGlyph>>,
}

impl GlyphRasterizer {
    pub fn new(mut settings: RasterSettings, subpixel_supported: bool) -> Self {
        if !subpixel_supported {
            settings.subpixel = SubpixelOrder::None;
        }
        Self {
            context: ScaleContext::new(),
            settings,
            cache: HashMap::new(),
        }
    }

    pub fn uses_subpixel(&self) -> bool {
        self.settings.subpixel != SubpixelOrder::None
    }

    pub fn rasterize(
        &mut self,
        font_system: &mut FontSystem,
        key: CacheKey,
    ) -> Option<&RasterGlyph> {
        if !self.cache.contains_key(&key) {
            if self.cache.len() >= 4096 {
                self.cache.clear();
            }
            let glyph = self.render_glyph(font_system, key);
            self.cache.insert(key, glyph);
        }
        self.cache.get(&key).and_then(|glyph| glyph.as_ref())
    }

    fn render_glyph(&mut self, font_system: &mut FontSystem, key: CacheKey) -> Option<RasterGlyph> {
        let settings = self.settings.clone();
        let font = font_system.get_font(key.font_id)?;
        let mut scaler = self
            .context
            .builder(font.as_swash())
            .size(f32::from_bits(key.font_size_bits))
            .hint(settings.hinting_enabled())
            .build();
        let offset = Vector::new(key.x_bin.as_float(), key.y_bin.as_float());
        let mut render = Render::new(&[
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Outline,
        ]);
        render.format(settings.swash_format());
        render.offset(offset);
        if key.flags.contains(CacheKeyFlags::FAKE_ITALIC) {
            render.transform(Some(Transform::skew(
                Angle::from_degrees(14.0),
                Angle::from_degrees(0.0),
            )));
        }
        let image = render.render(&mut scaler, key.glyph_id)?;
        Some(process_image(image, &settings))
    }
}

fn process_image(image: SwashImage, settings: &RasterSettings) -> RasterGlyph {
    let placement = image.placement;
    let mut data = image.data;
    let kind = match image.content {
        Content::Mask => {
            if !settings.antialias || settings.gamma != 1.0 {
                for byte in &mut data {
                    *byte = adjust_coverage(*byte, settings);
                }
            }
            RasterKind::Mask
        }
        Content::SubpixelMask => {
            for pixel in data.chunks_exact_mut(4) {
                for channel in &mut pixel[..3] {
                    *channel = adjust_coverage(*channel, settings);
                }
                pixel[3] = 255;
            }
            RasterKind::SubpixelMask
        }
        Content::Color => RasterKind::Color,
    };
    RasterGlyph {
        left: placement.left,
        top: placement.top,
        width: placement.width,
        height: placement.height,
        kind,
        data,
    }
}

fn adjust_coverage(byte: u8, settings: &RasterSettings) -> u8 {
    let mut value = byte as f32 / 255.0;
    if settings.gamma != 1.0 && value > 0.0 {
        value = value.powf(settings.gamma);
    }
    if !settings.antialias {
        value = if value >= 0.5 { 1.0 } else { 0.0 };
    }
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fontconfig_hinting_and_subpixel_settings() {
        let source = r#"
<fontconfig>
 <match target="font">
  <edit mode="assign" name="hinting"><bool>true</bool></edit>
  <edit mode="assign" name="hintstyle"><const>hintslight</const></edit>
  <edit mode="assign" name="antialias"><bool>true</bool></edit>
  <edit mode="assign" name="rgba"><const>rgb</const></edit>
 </match>
</fontconfig>
"#;
        let mut settings = RasterSettings::default();
        apply_fontconfig_settings(&mut settings, source);
        assert!(settings.hinting);
        assert_eq!(settings.hint_style, HintStyle::Slight);
        assert!(settings.antialias);
        assert_eq!(settings.subpixel, SubpixelOrder::Rgb);
        assert!(settings.hinting_enabled());
    }

    #[test]
    fn parses_xsettings_and_gtk_font_rendering_settings() {
        let xsettings = r#"
Xft/Hinting 0
Xft/HintStyle "hintfull"
Xft/Antialias 0
Xft/RGBA "bgr"
"#;
        let mut settings = RasterSettings::default();
        apply_xsettings(&mut settings, xsettings);
        assert!(!settings.hinting);
        assert_eq!(settings.hint_style, HintStyle::Full);
        assert!(!settings.antialias);
        assert_eq!(settings.subpixel, SubpixelOrder::Bgr);

        let mut settings = RasterSettings::default();
        apply_gtk_settings(
            &mut settings,
            "gtk-xft-hintstyle=hintmedium\ngtk-xft-rgba=none\ngtk-xft-antialias=1\n",
        );
        assert_eq!(settings.hint_style, HintStyle::Medium);
        assert_eq!(settings.subpixel, SubpixelOrder::None);
        assert!(settings.antialias);
    }

    #[test]
    fn coverage_gamma_and_binary_antialias_are_applied() {
        let settings = RasterSettings {
            antialias: true,
            gamma: 2.0,
            ..RasterSettings::default()
        };
        let value = adjust_coverage(128, &settings);
        assert!(value > 40 && value < 70, "gamma coverage was {value}");

        let settings = RasterSettings {
            antialias: false,
            gamma: 1.0,
            ..RasterSettings::default()
        };
        assert_eq!(adjust_coverage(0, &settings), 0);
        assert_eq!(adjust_coverage(127, &settings), 0);
        assert_eq!(adjust_coverage(128, &settings), 255);
        assert_eq!(adjust_coverage(255, &settings), 255);
    }
}
