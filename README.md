# file-converter

A command-line tool written in Rust that converts between **Markdown** and **PDF** in both directions, with full control over styling, fonts, colors, and page layout.

---

## Table of Contents

1. [What it does](#what-it-does)
2. [Quick start](#quick-start)
3. [Architecture overview](#architecture-overview)
4. [Direction 1: Markdown → PDF](#direction-1-markdown--pdf)
5. [Direction 2: PDF → Markdown](#direction-2-pdf--markdown)
6. [Configuration reference](#configuration-reference)
7. [How the code is organized](#how-the-code-is-organized)
8. [Key algorithms explained](#key-algorithms-explained)
9. [Dependencies and why they were chosen](#dependencies-and-why-they-were-chosen)
10. [Known limitations](#known-limitations)

---

## What it does

```
file-converter md2pdf  input.md   output.pdf  [--config theme.json]
file-converter pdf2md  input.pdf  output.md   [--config thresholds.json]
```

- **`md2pdf`** — Reads a Markdown file, renders it into a fully-styled HTML page, then asks a headless (invisible) Chrome browser to print that page to a PDF. The result looks like a polished document with colored headings, dark-background code blocks, proper margins, and correct page size.

- **`pdf2md`** — Reads a PDF file character-by-character (getting each character's exact position, font size, and font name), reconstructs lines of text, detects which lines are headings vs body text vs code, and writes a Markdown file.

---

## Quick start

### Prerequisites

| Requirement | Where to get it |
|---|---|
| Rust toolchain (rustc + cargo) | https://rustup.rs |
| Google Chrome (any recent version) | https://www.google.com/chrome |
| PDFium library | See below |

**PDFium** is a PDF-reading library made by Google (the same engine inside Chrome). You need one file placed in the same folder as the compiled binary:

- **Windows**: `pdfium.dll`
- **macOS**: `libpdfium.dylib`

Download the correct file from https://github.com/bblanchon/pdfium-binaries/releases and drop it next to the `file-converter.exe` (or `file-converter` binary).

### Build and run

```bash
# Build the project
cargo build

# Convert a Markdown file to PDF (default styling)
cargo run -- md2pdf my-document.md my-document.pdf

# Convert a PDF back to Markdown
cargo run -- pdf2md my-document.pdf recovered.md

# Use a custom theme for Markdown → PDF
cargo run -- md2pdf my-document.md my-document.pdf --config my-theme.json
```

---

## Architecture overview

The tool has **two completely independent pipelines**. They share only the configuration system.

```
┌─────────────────────────────────────────────────────────────────────┐
│                         file-converter                              │
│                                                                     │
│   CLI args (clap)                                                   │
│         │                                                           │
│         ▼                                                           │
│   Load config JSON (serde_json)                                     │
│         │                                                           │
│         ├─── md2pdf ───────────────────────────────────────────┐    │
│         │    1. Read .md file                                  │    │
│         │    2. Parse Markdown → HTML fragment (pulldown-cmark)│    │
│         │    3. Inject CSS from options → full HTML document   │    │
│         │    4. Write to temp file                             │    │
│         │    5. Open headless Chrome, navigate to temp file    │    │
│         │    6. Ask Chrome to print to PDF bytes               │    │
│         │    7. Write .pdf file                                │    │
│         │                                                      │    │
│         └─── pdf2md ───────────────────────────────────────────┘    │
│              1. Open PDF with PDFium library                        │
│              2. Read every character: position, font size, bold?    │
│              3. Group characters into lines (by y-coordinate)       │
│              4. Detect heading sizes from font size distribution    │
│              5. Classify each line: heading / code / body           │
│              6. Reconstruct paragraphs, lists, code blocks          │
│              7. Write .md file                                      │
└─────────────────────────────────────────────────────────────────────┘
```

---

## Direction 1: Markdown → PDF

### How it works step by step

**Step 1 — Parse Markdown to HTML**

The `pulldown-cmark` library reads the `.md` file and converts it to an HTML fragment. For example:
```markdown
## Hello World
This is **bold** text with `inline code`.
```
becomes:
```html
<h2>Hello World</h2>
<p>This is <strong>bold</strong> text with <code>inline code</code>.</p>
```

**Step 2 — Build a complete HTML document with injected CSS**

The `build_html` module wraps that HTML fragment in a complete `<!DOCTYPE html>` page with a `<style>` block. Every CSS value — font sizes, colors, margins, page size — comes from the `ResolvedOptions` struct (which is either the user's JSON config merged with defaults, or just the defaults).

Key CSS rules:
- `h1 { font-size: 24px; border-bottom: 3px solid <theme_color>; }`
- `pre { background: <code_block_bg>; border-left: 3px solid <code_block_border>; }`
- `@page { size: A4; margin: 18mm 16mm 20mm 16mm; }` — controls page size and margins
- `page-break-inside: avoid` on `pre` and `table` — prevents code blocks from being cut mid-page
- `print_background: true` is passed to Chrome so dark code block backgrounds actually print

**Step 3 — Chrome prints it to PDF**

The `headless_chrome` library launches Chrome in "headless" mode (no window appears), loads the HTML file, and calls Chrome's `PrintToPDF` API. This is the same function you'd use if you pressed Ctrl+P in Chrome and chose "Save as PDF". The result is PDF bytes that get written to the output file.

Chrome is used instead of a pure-Rust PDF library because it handles all the hard problems: font rendering, page-break heuristics, HTML/CSS layout, and Unicode text.

### Why Chrome instead of a Rust PDF library?

Pure-Rust PDF generation libraries exist (like `printpdf`) but they require you to handle font embedding, text layout, line-breaking, and every other layout problem yourself. Chrome's layout engine does all of this automatically and correctly. The tradeoff is that Chrome must be installed on the system.

---

## Direction 2: PDF → Markdown

This direction is the more complex one. PDFs don't store "paragraphs" or "headings" — they store individual characters at exact (x, y) positions on a page. Reconstructing document structure from that is a multi-stage process.

### How it works step by step

**Pass 1 — Collect every character with its metadata**

PDFium exposes each character in the PDF as an object with:
- Its Unicode code point (the actual character, e.g. `'A'`)
- `origin_x`, `origin_y` — its exact position on the page in PDF points (1 point = 1/72 inch)
- `scaled_font_size` — the font size in PDF points at which this character was rendered
- The font name (e.g. `"ArialBold"`, `"CascadiaCode"`)

The y-coordinate in a PDF is measured from the **bottom** of the page upward. The code converts it to top-down by computing `page_height - origin_y`, and adds `page_index * page_height` so characters from different pages sort in document order.

**Pass 2 — Detect heading size thresholds**

The tool collects all font sizes from Pass 1 and finds the 4 largest distinct sizes. These become the h1/h2/h3/h4 thresholds. The auto-detection algorithm:

1. Groups all font sizes into 0.25pt buckets and counts character occurrences per bucket
2. Discards any size that appears fewer than 25 times (filters out cover-page one-off large fonts)
3. Takes the largest remaining size as h1
4. Uses a 3.5pt gap from h1 to find h2 (skipping any intermediate decorative sizes)
5. Finds h3 and h4 with progressively smaller gaps

The user can override any or all thresholds in the config file with `h1_min_pt`, `h2_min_pt`, `h3_min_pt`.

**Pass 3 — Group characters into lines**

Characters are sorted top-to-bottom, then left-to-right. Characters whose y-coordinates differ by less than 3pt are considered to be on the same line (accounting for baseline variation within a line).

Within a line, word spaces are inserted where the horizontal gap between two characters exceeds 15% of the font size. This is necessary because PDFs don't store space characters explicitly — they're just gaps between characters.

**Pass 4 — Classify and render Markdown**

Each line gets a `BlockKind` based on its median font size:
- `font_size >= h1_min` → `Heading1` → `# ...`
- `font_size >= h2_min` → `Heading2` → `## ...`
- `font_size >= h3_min` → `Heading3` → `### ...`
- `font_size >= h4_min` → `Heading4` → `#### ...`
- all characters are monospace → `Code` → fenced code block
- everything else → `Body`

Body lines are accumulated into a buffer and flushed as paragraphs. The flush logic uses y-gaps to decide whether consecutive body lines belong to the same paragraph or are a table row, list item, or new paragraph:

| Gap size | Interpretation |
|---|---|
| ≤ `font_size × 1.9` | Same paragraph (wrapped line) |
| `font_size × 1.9` to 24pt | Tight row break (table cell, tight list) |
| > 24pt | New paragraph |

**Monospace detection**

A line is classified as code only if **every** character on it is monospace. This prevents table rows that contain inline code snippets (like `` `Ctrl+C` ``) from being misclassified as code blocks.

Font-name matching is used for monospace detection because Chrome's PDF embedder does not reliably set the PDF "fixed-pitch" flag. The names checked include: `mono`, `courier`, `consolas`, `cascadia`, `fira`, `inconsolata`, `jetbrains`, `menlo`, `monaco`, `hack`, `source code`, `lucidaconsole`.

On **Windows**, Chrome embeds monospace fonts with an empty name in the PDF (a PDFium limitation). Any character with an empty font name and a visible font size is treated as monospace.

**Bold and inline-code detection**

Within a body line (not all-monospace), the code builds `**bold**` and `` `inline code` `` spans:
- A character is bold if its font name contains `bold`, `black`, `heavy`, or `semibold`
- A character is inline code if its font is monospace but the line overall is not all-monospace
- If every character on the line is bold (as in headings), no `**...**` markers are emitted

**List item detection**

Chrome's `<ul>` bullets don't appear as `•` characters in PDFium's text stream; the bullet is rendered as a separate glyph. Instead, list items are detected by **indentation**: if a body line starts more than 10pt to the right of the document's global minimum x-start (the leftmost edge of any body paragraph), it's treated as a list item.

**Page number filtering**

PDF page numbers appear at the bottom of each page as isolated short digit strings. When a code block spans a page break, the page number lands inside the code block's character stream. Lines inside code blocks that consist entirely of 1–3 digits are discarded.

---

## Configuration reference

Both commands accept an optional `--config path/to/settings.json` file. All fields are optional; any omitted field uses its default.

### Typography

| Key | Type | Default | Description |
|---|---|---|---|
| `body_font_size` | number (px) | `11` | Body paragraph font size |
| `title_font_size` | number (px) | `24` | h1 heading font size |
| `h2_font_size` | number (px) | `17` | h2 heading font size |
| `h3_font_size` | number (px) | `13` | h3 heading font size |
| `font_family` | string | System sans-serif stack | CSS font-family for body text |
| `mono_family` | string | Cascadia Code / Fira Code stack | CSS font-family for code |

### Colors

All color values are CSS hex strings like `"#1a1a2e"`.

| Key | Default | Used for |
|---|---|---|
| `body_color` | `"#2d3748"` | Paragraph text |
| `title_color` | `"#1a1a2e"` | h1 and h2 headings |
| `h3_color` | `"#364fc7"` | h3 and h4 headings |
| `theme_color` | `"#7aa2f7"` | h1 border, blockquote border, links |
| `background_color` | `"#ffffff"` | Page background |
| `code_block_bg` | `"#0d1117"` | Code block background (dark) |
| `code_block_fg` | `"#e6edf3"` | Code block text |
| `code_block_border` | `"#7aa2f7"` | Left accent bar on code blocks |
| `inline_code_bg` | `"#eef0f8"` | Inline code background |
| `inline_code_fg` | `"#364fc7"` | Inline code text |

### Page layout

| Key | Default | Description |
|---|---|---|
| `page_size` | `"A4"` | `"A4"`, `"Letter"`, or `"A3"` |
| `margin_top` | `"18mm"` | Top page margin |
| `margin_bottom` | `"20mm"` | Bottom page margin |
| `margin_left` | `"16mm"` | Left page margin |
| `margin_right` | `"16mm"` | Right page margin |
| `line_height` | `1.6` | Line spacing multiplier |
| `code_font_size` | `9.5` (px) | Font size inside code blocks |

### PDF → Markdown heading thresholds

These are only used with `pdf2md`. If all three are omitted, thresholds are auto-detected from the PDF.

| Key | Type | Description |
|---|---|---|
| `h1_min_pt` | number (pt) | Font size (in PDF points) at or above which text is h1 |
| `h2_min_pt` | number (pt) | Font size at or above which text is h2 (and below h1) |
| `h3_min_pt` | number (pt) | Font size at or above which text is h3 (and below h2) |

**When to use manual thresholds**: if the auto-detected output has heading levels that are off by one (e.g. `##` where the original had `###`), measure the font sizes with the debug approach described below and set the thresholds explicitly.

### Example config files

**Dark developer theme (md2pdf)**
```json
{
  "title_color": "#cdd6f4",
  "h3_color": "#89b4fa",
  "theme_color": "#89b4fa",
  "body_color": "#cdd6f4",
  "background_color": "#1e1e2e",
  "code_block_bg": "#181825",
  "code_block_fg": "#cdd6f4",
  "code_block_border": "#89b4fa",
  "inline_code_bg": "#313244",
  "inline_code_fg": "#cba6f7"
}
```

**Manual heading thresholds (pdf2md)**
```json
{
  "h1_min_pt": 17.5,
  "h2_min_pt": 12.0,
  "h3_min_pt": 9.5
}
```

---

## How the code is organized

```
file-converter/
├── Cargo.toml          ← Rust project manifest (like package.json)
├── src/
│   ├── main.rs         ← CLI definition and entry point
│   ├── options.rs      ← Configuration structs and defaults
│   ├── build_html.rs   ← CSS/HTML template builder (used by md2pdf)
│   ├── md_to_pdf.rs    ← Markdown → PDF pipeline
│   └── pdf_to_md.rs    ← PDF → Markdown pipeline
```

### `main.rs`

Defines the CLI using the `clap` library. When the user types `file-converter md2pdf ...`, clap parses the arguments into a typed struct and calls the appropriate function. Error handling uses `anyhow` — if anything fails, a human-readable error with context is printed.

### `options.rs`

Two structs:

- **`ConvertOptions`** — All fields are `Option<T>` (nullable). Loaded from a JSON file with `serde_json`. Fields that are missing in the JSON file stay as `None`.
- **`ResolvedOptions`** — All fields are concrete (non-nullable). Built from `ConvertOptions` by filling in defaults for every `None` field. This is what the pipeline functions actually use.

### `build_html.rs`

Contains one main function: `build_html(body: &str, options: &ResolvedOptions) -> String`. It returns a complete HTML document as a string by interpolating all the style values from `ResolvedOptions` into a large format string. Also contains helper functions for unit conversion (`mm_to_inches` for Chrome's PDF API, `page_dimensions_inches` for standard paper sizes).

### `md_to_pdf.rs`

The Markdown-to-PDF pipeline. Calls `pulldown-cmark` to parse Markdown, calls `build_html` to wrap it in styled HTML, writes a temp file, launches `headless_chrome`, navigates to the file, and calls `print_to_pdf`. The temp file is cleaned up after the PDF is written.

### `pdf_to_md.rs`

The PDF-to-Markdown pipeline. The largest and most complex module. Contains:

- `pdf_to_md()` — public entry point, orchestrates the four passes
- `build_lines()` — groups `CharInfo` structs into `Line` structs
- `finalize_line()` — converts a vector of `CharInfo` into a `Line`, inserting spaces and bold/inline-code markers
- `auto_detect_thresholds()` — analyzes font size distribution to find h1/h2/h3/h4 boundaries
- `classify()` — assigns a `BlockKind` to a `Line`
- `render_markdown()` — walks all lines and produces the final Markdown string
- `flush_body_buf()` — converts accumulated body lines into paragraphs, lists, and table rows
- `emit_chunk()` — emits a single paragraph/list-item/table-row chunk
- `flush_code_buf()` — emits a fenced code block

---

## Key algorithms explained

### CSS pixels to PDF points

CSS uses `px` as its unit (at 96 DPI). PDFs use `pt` (points, where 1pt = 1/72 inch). Chrome converts between them:

```
1 px (CSS, at 96 DPI)  =  1/96 inch  =  72/96 pt  =  0.75 pt
```

So `h1 { font-size: 24px }` renders as **18pt** in the PDF. This conversion matters when setting manual heading thresholds: if you want to detect h1 headings from a PDF that was created with `title_font_size: 24`, set `h1_min_pt: 17.5` (slightly below 18 to allow for floating-point imprecision).

### Why font sizes in a PDF can be unexpected

When the `pdf2md` auto-detection produces wrong heading levels, it's usually because:

1. **Cover page or decorative text** — a title rendered at a very large size (e.g. 31.5pt = 42px) that exists on only one or two lines. The algorithm filters this out by requiring font sizes to appear in at least 25 characters before treating them as a heading level.

2. **Extra size between h1 and h2** — some PDFs have an intermediate size (e.g. 15pt table-of-contents dividers sitting between 18pt h1 and 12.75pt h2). The algorithm skips any size within 3.5pt of h1 when searching for the h2 boundary.

3. **Missing h3/h4** — if the PDF uses only two or three distinct heading sizes, the fallback defaults kick in.

When auto-detection fails, measure the actual font sizes by temporarily adding `eprintln!` debug output in `pdf_to_md.rs`, then set `h1_min_pt`, `h2_min_pt`, `h3_min_pt` explicitly in a config file.

### Line reconstruction from character positions

PDFs have no concept of "lines" — they store characters at arbitrary (x, y) positions. Grouping them into lines:

1. Sort all characters by y (top-to-bottom), breaking ties by x (left-to-right)
2. If the y-distance between two consecutive characters is > 3pt, start a new line
3. The 3pt threshold is chosen to be larger than baseline variation within a line (sub-1pt) but smaller than the gap to the next line (typically 13pt for 11px body text at 1.6 line-height)

### Gap-based paragraph detection

After grouping into lines, consecutive body lines are grouped into paragraphs based on the y-gap between them:

```
Normal wrapped line gap  =  font_size × line_height  =  8.25pt × 1.6  ≈  13.2pt
Table row gap            =  font_size × 1.6 + 2 × td_padding  ≈  21.8pt
Paragraph gap            =  line_gap + 2 × p_margin  ≈  25.5pt
```

The thresholds used:
- gap ≤ `font_size × 1.9` (≈15.7pt): same paragraph, continue accumulating
- gap between `font_size × 1.9` and 24pt: tight row break (table row — emit as a separate line but without a blank line)
- gap > 24pt: paragraph break (emit with a blank line)

---

## Dependencies and why they were chosen

| Crate | Version | Purpose |
|---|---|---|
| `clap` | 4 | CLI argument parsing. The `derive` feature lets you define the CLI as a Rust struct, which is clean and type-safe. |
| `anyhow` | 1 | Error handling. Lets you add context to errors ("cannot read file X") and propagate them up the call stack with `?`. |
| `serde` + `serde_json` | 1 | Deserializing the JSON config file into the `ConvertOptions` struct. |
| `pulldown-cmark` | 0.11 | Markdown to HTML conversion. CommonMark-compliant, pure Rust, zero system dependencies. |
| `headless_chrome` | 1.0 | Controls Chrome via the Chrome DevTools Protocol (CDP). Auto-discovers Chrome's install location on both macOS and Windows. |
| `pdfium-render` | 0.8 | Wraps Google's PDFium C library. The only Rust-friendly option that exposes per-character font size, which is required for layout-aware heading detection. |

**Why not use a pure-Rust PDF reader?** Libraries like `pdf-extract` only give you plain text — they don't expose per-character font sizes. Without font sizes, you can't tell headings apart from body text, so the PDF→Markdown conversion would be a flat stream of words.

---

## Known limitations

### Markdown → PDF

- **Chrome required** — the tool won't work without Google Chrome installed. Chrome's executable is found automatically on standard install paths.
- **No image support** — images referenced from Markdown are loaded relative to the temp HTML file, which may not find them. Place images in the same directory or use absolute paths.
- **Tables are not styled with borders** — the CSS uses `border-collapse: collapse` and `border-bottom` on rows, but no outer border on the table.

### PDF → Markdown

- **Pipe tables not reconstructed** — Markdown pipe tables (`| col | col |`) cannot be recovered because the PDF stores text as positioned characters with no column metadata. Tables appear as consecutive lines of text.
- **Images not extracted** — PDFs can contain raster images (photos, diagrams). These are silently ignored; only text is extracted.
- **Hyperlinks not preserved** — PDF link annotations are not read; URLs that appear as visible text will be captured, but anchor text pointing to a URL won't become a Markdown `[text](url)` link.
- **Complex layouts may confuse line reconstruction** — multi-column text, sidebars, or footnotes can produce garbled output because the tool assumes a single-column, top-to-bottom reading order.
- **Font name–based monospace detection** — if a PDF uses a monospace font with an unusual name not in the hardcoded list, code blocks may be missed. The workaround is to add the font name substring to the `is_mono_name` check in `pdf_to_md.rs`.
