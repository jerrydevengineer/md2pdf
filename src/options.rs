use std::path::Path;
use anyhow::Result;
use serde::Deserialize;

/// Partial config loaded from a JSON file. Every field is Option so the file
/// can omit any setting and fall back to the default.
#[derive(Debug, Deserialize, Default, Clone)]
pub struct ConvertOptions {
    // --- Typography ---
    pub body_font_size: Option<f32>,
    pub title_font_size: Option<f32>,
    pub h2_font_size: Option<f32>,
    pub h3_font_size: Option<f32>,
    pub font_family: Option<String>,
    pub mono_family: Option<String>,

    // --- Colors (hex strings: "#rrggbb") ---
    pub body_color: Option<String>,
    pub title_color: Option<String>,
    pub h2_color: Option<String>,
    pub h3_color: Option<String>,
    /// Accent color used for h1 border, blockquote border, and hr lines.
    pub theme_color: Option<String>,
    pub background_color: Option<String>,

    // --- Code blocks ---
    pub code_block_bg: Option<String>,
    pub code_block_fg: Option<String>,
    pub code_block_border: Option<String>,
    pub inline_code_bg: Option<String>,
    pub inline_code_fg: Option<String>,
    pub code_font_size: Option<f32>,

    // --- Page layout ---
    /// One of "A4", "Letter", or "A3".
    pub page_size: Option<String>,
    pub margin_top: Option<String>,
    pub margin_bottom: Option<String>,
    pub margin_left: Option<String>,
    pub margin_right: Option<String>,
    pub line_height: Option<f32>,

    // --- PDF → MD heading detection (font size in pt) ---
    /// When set, any text object >= this size is treated as an h1.
    /// When absent, the tool auto-detects from the PDF's font size distribution.
    pub h1_min_pt: Option<f32>,
    pub h2_min_pt: Option<f32>,
    pub h3_min_pt: Option<f32>,
}

impl ConvertOptions {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)?;
        let opts: Self = serde_json::from_str(&text)?;
        Ok(opts)
    }
}

/// Fully resolved options — no Option wrappers, every field has a concrete
/// value. Built by merging a ConvertOptions with the hardcoded defaults.
#[derive(Debug, Clone)]
pub struct ResolvedOptions {
    pub body_font_size: f32,
    pub title_font_size: f32,
    pub h2_font_size: f32,
    pub h3_font_size: f32,
    pub font_family: String,
    pub mono_family: String,
    pub body_color: String,
    pub title_color: String,
    pub h2_color: String,
    pub h3_color: String,
    pub theme_color: String,
    pub background_color: String,
    pub code_block_bg: String,
    pub code_block_fg: String,
    pub code_block_border: String,
    pub inline_code_bg: String,
    pub inline_code_fg: String,
    pub code_font_size: f32,
    pub page_size: String,
    pub margin_top: String,
    pub margin_bottom: String,
    pub margin_left: String,
    pub margin_right: String,
    pub line_height: f32,
    // Kept as Option — None means "auto-detect from the PDF"
    pub h1_min_pt: Option<f32>,
    pub h2_min_pt: Option<f32>,
    pub h3_min_pt: Option<f32>,
}

impl From<ConvertOptions> for ResolvedOptions {
    fn from(o: ConvertOptions) -> Self {
        Self {
            body_font_size:    o.body_font_size.unwrap_or(11.0),
            title_font_size:   o.title_font_size.unwrap_or(24.0),
            h2_font_size:      o.h2_font_size.unwrap_or(17.0),
            h3_font_size:      o.h3_font_size.unwrap_or(13.0),
            font_family:       o.font_family.unwrap_or_else(||
                "-apple-system, BlinkMacSystemFont, 'Segoe UI', Helvetica, Arial, sans-serif".into()),
            mono_family:       o.mono_family.unwrap_or_else(||
                "'Cascadia Code', 'Fira Code', 'Courier New', monospace".into()),
            body_color:        o.body_color.unwrap_or_else(|| "#2d3748".into()),
            title_color:       o.title_color.unwrap_or_else(|| "#1a1a2e".into()),
            h2_color:          o.h2_color.unwrap_or_else(|| "#1a1a2e".into()),
            h3_color:          o.h3_color.unwrap_or_else(|| "#364fc7".into()),
            theme_color:       o.theme_color.unwrap_or_else(|| "#7aa2f7".into()),
            background_color:  o.background_color.unwrap_or_else(|| "#ffffff".into()),
            code_block_bg:     o.code_block_bg.unwrap_or_else(|| "#0d1117".into()),
            code_block_fg:     o.code_block_fg.unwrap_or_else(|| "#e6edf3".into()),
            code_block_border: o.code_block_border.unwrap_or_else(|| "#7aa2f7".into()),
            inline_code_bg:    o.inline_code_bg.unwrap_or_else(|| "#eef0f8".into()),
            inline_code_fg:    o.inline_code_fg.unwrap_or_else(|| "#364fc7".into()),
            code_font_size:    o.code_font_size.unwrap_or(9.5),
            page_size:         o.page_size.unwrap_or_else(|| "A4".into()),
            margin_top:        o.margin_top.unwrap_or_else(|| "18mm".into()),
            margin_bottom:     o.margin_bottom.unwrap_or_else(|| "20mm".into()),
            margin_left:       o.margin_left.unwrap_or_else(|| "16mm".into()),
            margin_right:      o.margin_right.unwrap_or_else(|| "16mm".into()),
            line_height:       o.line_height.unwrap_or(1.6),
            h1_min_pt:         o.h1_min_pt,
            h2_min_pt:         o.h2_min_pt,
            h3_min_pt:         o.h3_min_pt,
        }
    }
}
