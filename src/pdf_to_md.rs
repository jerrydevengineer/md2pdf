use std::path::Path;
use anyhow::{Context, Result};
use pdfium_render::prelude::*;

use crate::options::ResolvedOptions;

// ── Per-character data collected from PDFium ──────────────────────────────────

#[derive(Debug, Clone)]
struct CharInfo {
    ch: char,
    x: f32,
    /// Actual right edge of the character glyph from PDFium tight bounding box.
    x_right: f32,
    /// Normalised y: 0 = top of page 0, increases downward across pages.
    y: f32,
    font_size: f32,
    is_mono: bool,
    is_bold: bool,
}

// ── A reconstructed line of text ──────────────────────────────────────────────

#[derive(Debug, Clone)]
struct Line {
    text: String,
    /// Median font size of characters on this line.
    font_size: f32,
    is_mono: bool,
    /// Y-coordinate of the first character (top-down, page-offset).
    y: f32,
    /// X-coordinate of the first character (left edge of text on this line).
    x: f32,
}

// ── Block kind ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
enum BlockKind {
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Code,
    Body,
}

// ── Public entry point ────────────────────────────────────────────────────────

pub fn pdf_to_md(input: &Path, output: &Path, opts: &ResolvedOptions) -> Result<()> {
    let bindings = Pdfium::bind_to_library(
        Pdfium::pdfium_platform_library_name_at_path("./"),
    )
    .or_else(|_| Pdfium::bind_to_system_library())
    .context(
        "PDFium library not found.\n\
         Download it from https://github.com/bblanchon/pdfium-binaries/releases\n\
         and place pdfium.dll (Windows) or libpdfium.dylib (macOS) next to the binary.",
    )?;

    let pdfium = Pdfium::new(bindings);

    let document = pdfium
        .load_pdf_from_file(input, None)
        .with_context(|| format!("cannot open {}", input.display()))?;

    // ── Pass 1: collect every character with its position ─────────────────────

    let mut all_chars: Vec<CharInfo> = Vec::new();
    let mut all_sizes: Vec<f32> = Vec::new();

    for (page_idx, page) in document.pages().iter().enumerate() {
        let page_height = page.height().value;
        let page_text = match page.text() {
            Ok(t) => t,
            Err(_) => continue,
        };

        for ch_item in page_text.chars().iter() {
            let ch = match ch_item.unicode_char() {
                Some(c) if !c.is_control() => c,
                _ => continue,
            };

            let origin_x = match ch_item.origin_x() {
                Ok(p) => p.value,
                Err(_) => continue,
            };
            let origin_y = match ch_item.origin_y() {
                Ok(p) => p.value,
                Err(_) => continue,
            };

            let font_size = ch_item.scaled_font_size().value;
            if font_size <= 0.0 {
                continue;
            }
            // Chrome encodes word spaces as zero-width 1pt marker glyphs.
            // They have no visual extent (xr == x) but still pass font_size > 0.
            // Skip them — word boundaries are detected from positional gaps instead.
            if ch == ' ' && font_size < 2.0 {
                continue;
            }

            let font_name_raw = ch_item.font_name();
            let font_name_lc = font_name_raw.to_lowercase();

            // font_is_fixed_pitch() is unreliable for embedded web fonts (Chrome's
            // Cascadia Code / Fira Code don't always set the PDF fixed-pitch flag).
            // Fall back to matching the font name against known monospace families.
            let is_mono_name = font_name_lc.contains("mono")
                || font_name_lc.contains("courier")
                || font_name_lc.contains("consolas")
                || font_name_lc.contains("cascadia")
                || font_name_lc.contains("fira")
                || font_name_lc.contains("inconsolata")
                || font_name_lc.contains("jetbrains")
                || font_name_lc.contains("menlo")
                || font_name_lc.contains("monaco")
                || font_name_lc.contains("hack")
                || font_name_lc.contains("source code")
                || font_name_lc.contains("lucidaconsole");
            // On Windows, Chrome embeds the monospace font with an empty name (PDFium
            // can't read the subset name). Treat any empty-named font with a visible
            // size as monospace — it's always the code-block font in our PDFs.
            let is_mono_unnamed = font_name_raw.is_empty() && font_size >= 5.0;
            let is_mono = ch_item.font_is_fixed_pitch() || is_mono_name || is_mono_unnamed;

            // Detect bold from font name (covers "Bold", "Black", "Heavy", "SemiBold").
            let is_bold = font_name_lc.contains("bold")
                || font_name_lc.contains("black")
                || font_name_lc.contains("heavy")
                || font_name_lc.contains("semibold");

            // Use the loose bounding box right edge for the character cell advance width.
            // loose_bounds() uses FPDFText_GetLooseCharBox which gives cell width (advance),
            // not just ink bounds — prevents false spaces inside narrow glyphs like '1' or 'i'.
            // Fall back to a rough estimate if the call fails.
            #[allow(deprecated)]
            let x_right = ch_item
                .loose_bounds()
                .map(|r| r.right.value)
                .unwrap_or(origin_x + font_size * 0.55);

            // Convert PDF y (bottom-up) to top-down, offset by page index so
            // pages are ordered correctly when we sort all chars together.
            let y_top_down = (page_idx as f32) * page_height + (page_height - origin_y);


            all_sizes.push(font_size);
            all_chars.push(CharInfo {
                ch,
                x: origin_x,
                x_right,
                y: y_top_down,
                font_size,
                is_mono,
                is_bold,
            });
        }
    }

    if all_chars.is_empty() {
        anyhow::bail!("No text found in {}", input.display());
    }

    // ── Pass 2: determine heading size thresholds ─────────────────────────────

    let (h1_min, h2_min, h3_min, h4_min) = match (opts.h1_min_pt, opts.h2_min_pt, opts.h3_min_pt) {
        (Some(h1), Some(h2), Some(h3)) => {
            // h4 threshold always auto-detected even when h1/h2/h3 are overridden.
            let (_, _, _, h4) = auto_detect_thresholds(&all_sizes);
            (h1, h2, h3, h4)
        }
        _ => auto_detect_thresholds(&all_sizes),
    };

    // ── Pass 3: group characters into lines ───────────────────────────────────

    let lines = build_lines(all_chars);

    // ── Pass 4: classify lines and render Markdown ────────────────────────────

    let md = render_markdown(&lines, h1_min, h2_min, h3_min, h4_min);

    std::fs::write(output, md.trim_end())
        .with_context(|| format!("cannot write {}", output.display()))?;

    println!("Markdown written → {}", output.display());
    Ok(())
}

// ── Line reconstruction ───────────────────────────────────────────────────────

fn build_lines(mut chars: Vec<CharInfo>) -> Vec<Line> {
    // Sort top-to-bottom, then left-to-right.
    chars.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    // Group characters whose y-coordinates are within LINE_GAP of each other
    // into the same line.
    const LINE_GAP: f32 = 3.0;

    let mut line_groups: Vec<Vec<CharInfo>> = Vec::new();
    let mut current: Vec<CharInfo> = Vec::new();

    for ch in chars {
        if let Some(last) = current.last() {
            if (ch.y - last.y).abs() > LINE_GAP {
                line_groups.push(std::mem::take(&mut current));
            }
        }
        current.push(ch);
    }
    if !current.is_empty() {
        line_groups.push(current);
    }

    line_groups
        .into_iter()
        .filter_map(finalize_line)
        .collect()
}

/// Turn a group of same-y characters into a `Line`, inserting spaces where
/// the horizontal gap between characters is larger than ~40 % of the font size.
/// Emits `**...**` around bold runs and `` `...` `` around inline mono runs,
/// except when the whole line is bold (heading) or whole line is mono (code block).
fn finalize_line(mut chars: Vec<CharInfo>) -> Option<Line> {
    // Sort left-to-right within the line.
    chars.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));

    let font_size = median_font_size(&chars);
    // A line is a code-block line only when EVERY character comes from the mono font.
    // Genuine fenced-code lines are 100 % monospace; any mix (inline code inside body,
    // table rows with `backtick` shortcuts, "→ `cmd`" results) has at least one
    // non-mono char and must be rendered as a body line with inline `code` spans.
    let is_mono = !chars.is_empty() && chars.iter().all(|c| c.is_mono);

    let line_y = chars.first().map(|c| c.y).unwrap_or(0.0);
    // After sorting left-to-right, the first character gives the left edge of this line.
    let line_x = chars.first().map(|c| c.x).unwrap_or(0.0);

    // If the line is entirely/mostly monospace, emit plain text (will be fenced as a code block).
    if is_mono {
        let mut text = String::new();
        let mut prev_right: Option<f32> = None;
        for ch in &chars {
            if let Some(right) = prev_right {
                let gap = ch.x - right;
                if gap > ch.font_size * 0.15 {
                    text.push(' ');
                }
            }
            text.push(ch.ch);
            prev_right = Some(ch.x_right);
        }
        let text = text.trim().to_string();
        return if text.is_empty() { None } else { Some(Line { text, font_size, is_mono: true, y: line_y, x: line_x }) };
    }

    // For non-mono lines, check if the line is entirely bold (heading lines are all-bold).
    let bold_count = chars.iter().filter(|c| c.is_bold).count();
    let all_bold = bold_count == chars.len();

    // Build a flat string with optional **bold** and `inline code` markers.
    // Track current "run kind": None = normal, Some(true) = bold, Some(false) = inline mono.
    let mut text = String::new();
    let mut prev_right: Option<f32> = None;
    // run_kind: 0 = normal, 1 = bold, 2 = inline-mono
    let mut run_kind: u8 = 0;

    for ch in &chars {
        if let Some(right) = prev_right {
            let gap = ch.x - right;
            if gap > ch.font_size * 0.15 {
                // Close any open span before inserting the space.
                if run_kind == 1 { text.push_str("**"); run_kind = 0; }
                if run_kind == 2 { text.push('`'); run_kind = 0; }
                text.push(' ');
            }
        }

        // Determine the kind for this character.
        let ch_kind: u8 = if ch.is_mono { 2 } else if ch.is_bold && !all_bold { 1 } else { 0 };

        if ch_kind != run_kind {
            // Close the previous run.
            match run_kind {
                1 => text.push_str("**"),
                2 => text.push('`'),
                _ => {}
            }
            // Open the new run (only emit markers for bold/mono transitions on mixed lines).
            match ch_kind {
                1 => text.push_str("**"),
                2 => text.push('`'),
                _ => {}
            }
            run_kind = ch_kind;
        }

        text.push(ch.ch);
        prev_right = Some(ch.x_right);
    }

    // Close any still-open run.
    match run_kind {
        1 => text.push_str("**"),
        2 => text.push('`'),
        _ => {}
    }

    let text = text.trim().to_string();
    if text.is_empty() {
        return None;
    }

    Some(Line { text, font_size, is_mono: false, y: line_y, x: line_x })
}

fn median_font_size(chars: &[CharInfo]) -> f32 {
    if chars.is_empty() {
        return 0.0;
    }
    let mut sizes: Vec<f32> = chars.iter().map(|c| c.font_size).collect();
    sizes.sort_by(|a, b| a.partial_cmp(b).unwrap());
    sizes[sizes.len() / 2]
}

// ── Threshold auto-detection ──────────────────────────────────────────────────

fn auto_detect_thresholds(sizes: &[f32]) -> (f32, f32, f32, f32) {
    // Count character occurrences per size bucket (0.25 pt resolution).
    let mut counts: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for &s in sizes {
        if s > 0.0 {
            *counts.entry((s * 4.0).round() as u32).or_insert(0) += 1;
        }
    }

    // Build unique list sorted descending, merging sizes within 0.5 pt.
    let mut unique: Vec<f32> = sizes.iter().copied().filter(|&s| s > 0.0).collect();
    unique.sort_by(|a, b| b.partial_cmp(a).unwrap());
    unique.dedup_by(|a, b| (*a - *b).abs() < 0.5);

    // Require at least 25 character occurrences to be considered a heading-level
    // size.  This filters out cover-page one-off large fonts (e.g. a 31.5 pt title
    // that appears in only ~12 characters) which would otherwise push the entire
    // heading schedule up by one level.
    let candidates: Vec<f32> = unique.iter().copied()
        .filter(|&s| {
            let key = (s * 4.0).round() as u32;
            counts.get(&key).copied().unwrap_or(0) >= 25
        })
        .collect();

    let h1 = candidates.first().copied().unwrap_or(18.0);
    // Use a 3.5 pt gap from h1 to h2 so that any intermediate-size entries that
    // sit between the true h1 and h2 sizes (e.g. a 15 pt ToC section marker
    // between a standard 18 pt h1 and 12.75 pt h2) are skipped over and collapse
    // into the h1 level rather than displacing the h2 threshold.
    let h2 = candidates.iter().copied().find(|&s| s < h1 - 3.5).unwrap_or(h1 - 5.0);
    let h3 = candidates.iter().copied().find(|&s| s < h2 - 1.5).unwrap_or(h2 - 3.0);
    let h4 = candidates.iter().copied().find(|&s| s < h3 - 0.5).unwrap_or(h3 - 1.0);

    (h1, h2, h3, h4)
}

// ── Markdown rendering ────────────────────────────────────────────────────────

fn classify(line: &Line, h1_min: f32, h2_min: f32, h3_min: f32, h4_min: f32) -> BlockKind {
    if line.is_mono {
        return BlockKind::Code;
    }
    if line.font_size >= h1_min {
        BlockKind::Heading1
    } else if line.font_size >= h2_min {
        BlockKind::Heading2
    } else if line.font_size >= h3_min {
        BlockKind::Heading3
    } else if line.font_size >= h4_min {
        BlockKind::Heading4
    } else {
        BlockKind::Body
    }
}

/// Returns `true` if this body line looks like a list item.
/// Bullet items start with '•', '-', or '–' followed by a space.
/// Numbered items start with one or more digits followed by '. '.
fn is_list_item(text: &str) -> bool {
    let t = text.trim_start();
    if t.starts_with("• ") || t.starts_with("- ") || t.starts_with("– ") {
        return true;
    }
    // Numbered: "1. ", "12. ", etc.
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        let rest = &t[digits.len()..];
        if rest.starts_with(". ") {
            return true;
        }
    }
    false
}

/// Normalise a bullet list item to use '-' and strip the leading bullet char.
fn normalise_list_item(text: &str) -> String {
    let t = text.trim_start();
    if let Some(rest) = t.strip_prefix("• ") {
        return format!("- {}", rest.trim_start());
    }
    if let Some(rest) = t.strip_prefix("– ") {
        return format!("- {}", rest.trim_start());
    }
    // Already starts with '- ' or is a numbered item — return as-is.
    t.to_string()
}

// buf: (text, font_size, y, x)
fn flush_body_buf(buf: &mut Vec<(String, f32, f32, f32)>, global_base_x: f32, out: &mut String) {
    if buf.is_empty() {
        return;
    }
    let mut chunk: Vec<String> = Vec::new();
    let mut chunk_x: f32 = 0.0;
    let mut prev_y: f32 = 0.0;
    let mut prev_fs: f32 = 0.0;
    let mut any_list = false;

    for (text, fs, y, x) in buf.drain(..) {
        if !chunk.is_empty() {
            let gap = y - prev_y;
            // Nominal wrapped-line gap = fs * 1.6 ≈ 13.2pt (line-height default).
            // Table rows (td padding: 6px each side → ~4.5pt) gap ≈ 16–17pt.
            // List items (li margin: 4px 0 → ~3pt each) gap ≈ 16–19pt.
            // Paragraph gap ≈ 25pt+ (body margin: 8px 0 → ~6pt above+below).
            //
            // Strategy: non-indented lines (table rows, paragraphs) use a higher
            // split threshold (2.5×) so table rows stay joined, but at paragraph-level
            // gaps (2.5×+) they split. Indented lines (list items) keep 1.9× so each
            // list item emits as its own bullet.
            let is_indented = chunk_x > global_base_x + 10.0;
            let split: Option<bool> = if is_indented {
                // List item gap (~16-19pt) > 1.9× → split into bullets
                if gap > prev_fs * 1.9 { Some(false) } else { None }
            } else {
                // Table rows inherit line-height:1.6, so row gap = font×1.6 + 2×padding_v
                // = 7.5×1.6 + 9 ≈ 21.8pt. Paragraph gaps (p { margin:8px 0 }) ≥ 25pt.
                // Use a fixed 24pt absolute cutoff to separate the two clusters.
                if gap > 24.0 { Some(false) }           // paragraph break → loose
                else if gap > prev_fs * 1.9 { Some(true) }  // row break → tight
                else { None }                               // wrapped line → same chunk
            };
            if let Some(tight) = split {
                emit_chunk(&mut chunk, chunk_x, global_base_x, &mut any_list, tight, out);
                chunk_x = x;
            }
        } else {
            chunk_x = x;
        }
        chunk.push(text);
        prev_y = y;
        prev_fs = fs;
    }
    emit_chunk(&mut chunk, chunk_x, global_base_x, &mut any_list, false, out);

    if !out.ends_with("\n\n") {
        out.push('\n');
    }
}

fn emit_chunk(chunk: &mut Vec<String>, chunk_x: f32, base_x: f32, any_list: &mut bool, tight: bool, out: &mut String) {
    if chunk.is_empty() {
        return;
    }
    // Merge adjacent bold/code spans that were split across PDF line boundaries.
    // e.g. "**word1** **word2**" → "**word1 word2**", "`a` `b`" → "`a b`"
    let raw = chunk.join(" ");
    let joined = raw.replace("** **", " ").replace("` `", " ");

    // A chunk is a list item if it starts with a bullet/number prefix OR if it
    // is indented more than 10pt to the right of the minimum x-start in the block
    // (Chrome's CSS ul { padding-left: 20px } ≈ 15pt indent, list items have no bullet
    // in the PDF text stream but ARE indented).
    let indented = chunk_x > base_x + 10.0;
    if is_list_item(&joined) {
        out.push_str(&normalise_list_item(&joined));
        out.push('\n');
        *any_list = true;
    } else if indented {
        out.push_str("- ");
        out.push_str(&joined);
        out.push('\n');
        *any_list = true;
    } else {
        if *any_list {
            out.push('\n');
            *any_list = false;
        }
        out.push_str(&joined);
        if tight {
            out.push('\n');
        } else {
            out.push_str("\n\n");
        }
    }
    chunk.clear();
}

fn flush_code_buf(buf: &mut Vec<String>, out: &mut String) {
    if buf.is_empty() {
        return;
    }
    out.push_str("```\n");
    for line in buf.drain(..) {
        // Skip standalone page numbers (1–3 digit strings) that leak into code
        // blocks when a PDF page break falls inside a fenced code block.
        let t = line.trim();
        if !t.is_empty() && t.len() <= 3 && t.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("```\n\n");
}

fn render_markdown(lines: &[Line], h1_min: f32, h2_min: f32, h3_min: f32, h4_min: f32) -> String {
    let mut out = String::new();

    // Pre-compute the global minimum x-start across all body lines (non-heading, non-code).
    // Body paragraphs start at the page's left margin (~87pt for default settings).
    // List items are indented by ul { padding-left: 20px } ≈ 15pt further to the right.
    // Any body line whose x > global_base_x + 10pt is treated as a list item.
    let global_base_x = lines.iter()
        .filter(|l| !l.is_mono && classify(l, h1_min, h2_min, h3_min, h4_min) == BlockKind::Body)
        .map(|l| l.x)
        .fold(f32::MAX, f32::min);

    // (text, font_size, y, x)
    let mut body_buf: Vec<(String, f32, f32, f32)> = Vec::new();
    let mut code_buf: Vec<String> = Vec::new();
    let mut in_code = false;

    for line in lines {
        let kind = classify(line, h1_min, h2_min, h3_min, h4_min);

        match kind {
            BlockKind::Body => {
                if in_code {
                    flush_code_buf(&mut code_buf, &mut out);
                    in_code = false;
                }
                body_buf.push((line.text.clone(), line.font_size, line.y, line.x));
            }
            BlockKind::Code => {
                flush_body_buf(&mut body_buf, global_base_x, &mut out);
                in_code = true;
                code_buf.push(line.text.clone());
            }
            BlockKind::Heading1 | BlockKind::Heading2 | BlockKind::Heading3 | BlockKind::Heading4 => {
                flush_body_buf(&mut body_buf, global_base_x, &mut out);
                if in_code {
                    flush_code_buf(&mut code_buf, &mut out);
                    in_code = false;
                }
                let prefix = match kind {
                    BlockKind::Heading1 => "#",
                    BlockKind::Heading2 => "##",
                    BlockKind::Heading3 => "###",
                    _                   => "####",
                };
                // Strip redundant **bold** markers — the heading prefix already conveys emphasis.
                // Also collapse any double-spaces that stripping leaves behind.
                let heading_text = line.text.replace("**", "").replace("  ", " ");
                out.push_str(&format!("{} {}\n\n", prefix, heading_text));
            }
        }
    }

    flush_body_buf(&mut body_buf, global_base_x, &mut out);
    if in_code {
        flush_code_buf(&mut code_buf, &mut out);
    }

    out
}
