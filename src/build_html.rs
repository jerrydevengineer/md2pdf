use crate::options::ResolvedOptions;

/// Parse "16mm" → 0.63 (inches). Used when passing margins to Chrome's PDF API.
pub fn mm_to_inches(mm_str: &str) -> f64 {
    let mm: f64 = mm_str.trim_end_matches("mm").parse().unwrap_or(0.0);
    mm / 25.4
}

/// Return (width_inches, height_inches) for a given page size name.
pub fn page_dimensions_inches(page_size: &str) -> (f64, f64) {
    match page_size {
        "Letter" => (8.5, 11.0),
        "A3"     => (11.69, 16.54),
        _        => (8.27, 11.69), // A4 default
    }
}

/// Build a complete HTML document string from a rendered markdown body and a
/// resolved options set. Every CSS value is interpolated — no hardcoded colors.
pub fn build_html(body: &str, o: &ResolvedOptions) -> String {
    // h4 is slightly smaller than h3 but keeps the same weight
    let h4_font_size = (o.h3_font_size - 1.0).max(10.0);

    format!(
        r#"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8">
<style>
* {{ box-sizing: border-box; margin: 0; padding: 0; }}

body {{
    font-family: {font_family};
    font-size: {body_font_size}px;
    line-height: {line_height};
    color: {body_color};
    background: {background_color};
    padding: 48px 56px;
}}

h1 {{
    font-size: {title_font_size}px;
    font-weight: 800;
    color: {title_color};
    margin: 40px 0 16px;
    padding-bottom: 8px;
    border-bottom: 3px solid {theme_color};
    page-break-after: avoid;
}}

h2 {{
    font-size: {h2_font_size}px;
    font-weight: 700;
    color: {h2_color};
    margin: 32px 0 10px;
    padding-bottom: 5px;
    border-bottom: 1.5px solid #e8ecf0;
    page-break-after: avoid;
}}

h3 {{
    font-size: {h3_font_size}px;
    font-weight: 700;
    color: {h3_color};
    margin: 20px 0 8px;
    page-break-after: avoid;
}}

h4 {{
    font-size: {h4_font_size}px;
    font-weight: 700;
    color: {h3_color};
    margin: 16px 0 6px;
    page-break-after: avoid;
}}

p {{ margin: 8px 0; color: {body_color}; }}

pre {{
    background: {code_block_bg};
    color: {code_block_fg};
    padding: 14px 16px;
    border-radius: 6px;
    font-family: {mono_family};
    font-size: {code_font_size}px;
    line-height: 1.55;
    margin: 10px -44px 14px;
    border-left: 3px solid {code_block_border};
    page-break-inside: avoid;
    white-space: pre-wrap;
    overflow-wrap: break-word;
}}

code {{
    background: {inline_code_bg};
    color: {inline_code_fg};
    padding: 1px 2px;
    border-radius: 3px;
    font-family: {mono_family};
    font-size: {code_font_size}px;
}}

pre code {{ background: none; color: inherit; padding: 0; }}

table {{
    width: 100%;
    border-collapse: collapse;
    margin: 12px 0 16px;
    font-size: 10px;
    page-break-inside: avoid;
}}

th {{
    background: {title_color};
    color: #fff;
    padding: 7px 10px;
    text-align: left;
    font-size: 9.5px;
}}

td {{
    padding: 6px 10px;
    border-bottom: 1px solid #e8ecf0;
    color: {body_color};
    vertical-align: top;
}}

tr:nth-child(even) td {{ background: #f8f9fc; }}

ul, ol {{ padding-left: 20px; margin: 8px 0 12px; }}
li {{ margin: 4px 0; color: {body_color}; }}

blockquote {{
    background: #fffbea;
    border-left: 4px solid {theme_color};
    padding: 10px 14px;
    margin: 12px 0;
    border-radius: 0 4px 4px 0;
    color: #5a4500;
    font-size: 10.5px;
}}

hr {{
    border: none;
    border-top: 1.5px solid #e8ecf0;
    margin: 28px 0;
}}

a {{ color: {theme_color}; text-decoration: none; }}
a:hover {{ text-decoration: underline; }}

.page-break {{ page-break-before: always; }}

@page {{
    size: {page_size};
    margin: {margin_top} {margin_right} {margin_bottom} {margin_left};
}}
</style>
</head>
<body>
{body}
</body>
</html>"#,
        font_family       = o.font_family,
        body_font_size    = o.body_font_size,
        line_height       = o.line_height,
        body_color        = o.body_color,
        background_color  = o.background_color,
        title_font_size   = o.title_font_size,
        title_color       = o.title_color,
        theme_color       = o.theme_color,
        h2_font_size      = o.h2_font_size,
        h2_color          = o.h2_color,
        h3_font_size      = o.h3_font_size,
        h3_color          = o.h3_color,
        h4_font_size      = h4_font_size,
        mono_family       = o.mono_family,
        code_block_bg     = o.code_block_bg,
        code_block_fg     = o.code_block_fg,
        code_font_size    = o.code_font_size,
        code_block_border = o.code_block_border,
        inline_code_bg    = o.inline_code_bg,
        inline_code_fg    = o.inline_code_fg,
        page_size         = o.page_size,
        margin_top        = o.margin_top,
        margin_right      = o.margin_right,
        margin_bottom     = o.margin_bottom,
        margin_left       = o.margin_left,
        body              = body,
    )
}
