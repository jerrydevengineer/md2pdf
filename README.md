# file-converter

A command-line tool written in Rust that converts between **Markdown** and **PDF** in both directions, with full control over styling, fonts, colors, and page layout.

---

## Commands

| Command | What it does |
|---|---|
| `file-converter md2pdf input.md output.pdf` | One Markdown file → styled PDF |
| `file-converter merge2pdf a.md b.md --output book.pdf` | Multiple Markdown files → one PDF |
| `file-converter merge-pdf a.pdf b.pdf --output combined.pdf` | Multiple existing PDFs → one PDF |
| `file-converter pdf2md input.pdf output.md` | PDF → Markdown (heading-aware) |

All commands accept an optional `--config theme.json` to control fonts, colors, and page layout.

---

## Quick Start

### Prerequisites

| Requirement | Where to get it |
|---|---|
| Rust toolchain | https://rustup.rs |
| Google Chrome | https://www.google.com/chrome |
| PDFium library (`pdfium.dll`) | See below — only needed for `pdf2md` |

**PDFium** is only required for the `pdf2md` command. Download the correct binary from https://github.com/bblanchon/pdfium-binaries/releases and place it next to the compiled binary:

- Windows: `pdfium.dll`
- macOS: `libpdfium.dylib`

### Install once, use anywhere

```bash
# Clone and enter the project
git clone https://github.com/jerrydevengineer/file-converter
cd file-converter

# Install to ~/.cargo/bin (already on your PATH after Rust setup)
cargo install --path .
```

After this, `file-converter` works from any folder on your system.

### Or build and run locally

```bash
cargo build
cargo run -- md2pdf my-notes.md my-notes.pdf
```

---

## Usage Examples

### Markdown → PDF

```bash
# Default styling
file-converter md2pdf notes.md notes.pdf

# With ebook theme (warm background, Georgia serif, comfortable margins)
file-converter md2pdf notes.md notes.pdf --config ebook-theme.json

# With large-font ebook theme (19px body, ideal for ebook readers)
file-converter md2pdf notes.md notes.pdf --config ebook-theme-big.json
```

### Merge Markdown files → one PDF

```bash
# Simple
file-converter merge2pdf chapter1.md chapter2.md chapter3.md --output book.pdf

# With theme, files in different folders
file-converter merge2pdf \
  /path/to/section1.md \
  /path/to/section2.md \
  --output /path/to/book.pdf \
  --config /path/to/file-converter/ebook-theme-big.json
```

Pages from each file are separated by a page break. Files are merged in the order you list them.

### Merge existing PDFs → one PDF

```bash
file-converter merge-pdf part1.pdf part2.pdf part3.pdf --output combined.pdf
```

This is a binary page merge — fonts, images, and layout are preserved exactly. No re-rendering.

### PDF → Markdown

```bash
# Auto-detect heading sizes
file-converter pdf2md report.pdf report.md

# With explicit heading thresholds (in PDF points)
file-converter pdf2md report.pdf report.md --config thresholds.json
```

---

## Configuration

All fields are optional. Missing fields use their defaults.

### Typography

| Key | Default | Description |
|---|---|---|
| `font_family` | System sans-serif | CSS font-family for body text |
| `mono_family` | Cascadia Code / Fira Code | CSS font-family for code |
| `body_font_size` | `11.0` px | Body paragraph font size |
| `title_font_size` | `24.0` px | h1 heading size |
| `h2_font_size` | `17.0` px | h2 heading size |
| `h3_font_size` | `13.0` px | h3 heading size |
| `code_font_size` | `9.5` px | Code block font size — keep small even with large body |
| `line_height` | `1.6` | Line spacing multiplier |

### Colors

All values are CSS hex strings (`"#rrggbb"`).

| Key | Default | Used for |
|---|---|---|
| `body_color` | `"#2d3748"` | Paragraph text |
| `title_color` | `"#1a1a2e"` | h1/h2 headings |
| `h3_color` | `"#364fc7"` | h3/h4 headings |
| `theme_color` | `"#7aa2f7"` | h1 border, blockquote, links |
| `background_color` | `"#ffffff"` | Page background |
| `code_block_bg` | `"#0d1117"` | Code block background |
| `code_block_fg` | `"#e6edf3"` | Code block text |
| `code_block_border` | `"#7aa2f7"` | Left accent bar on code blocks |
| `inline_code_bg` | `"#eef0f8"` | Inline code background |
| `inline_code_fg` | `"#364fc7"` | Inline code text |

### Page layout

| Key | Default | Description |
|---|---|---|
| `page_size` | `"A4"` | `"A4"`, `"Letter"`, or `"A3"` |
| `margin_top` | `"18mm"` | Top margin |
| `margin_bottom` | `"20mm"` | Bottom margin |
| `margin_left` | `"16mm"` | Left margin |
| `margin_right` | `"16mm"` | Right margin |

### PDF → Markdown thresholds (pdf2md only)

| Key | Description |
|---|---|
| `h1_min_pt` | Font size in PDF points at or above which text is treated as h1 |
| `h2_min_pt` | Font size at or above which text is h2 (and below h1) |
| `h3_min_pt` | Font size at or above which text is h3 (and below h2) |

If omitted, thresholds are auto-detected from the document's font size distribution.

### Example: Ebook theme

```json
{
  "font_family": "Georgia, 'Times New Roman', serif",
  "body_font_size": 19.0,
  "code_font_size": 11.0,
  "background_color": "#faf9f7",
  "code_block_bg": "#f1f5f9",
  "code_block_fg": "#1e293b",
  "margin_left": "12mm",
  "margin_right": "12mm",
  "line_height": 1.85
}
```

> **Important:** Keep `code_font_size` at `11.0` or lower regardless of how large `body_font_size` is. At 17px+, wide diagrams overflow the page width and tall code blocks get split across pages — both of which Chrome cannot fix with `page-break-inside: avoid`.

### Example: Manual heading thresholds

```json
{
  "h1_min_pt": 17.5,
  "h2_min_pt": 12.0,
  "h3_min_pt": 9.5
}
```

---

## How It Works

### Markdown → PDF pipeline

```
.md file
  → pulldown-cmark (parse Markdown to HTML fragment)
  → build_html.rs  (inject CSS from config → complete HTML document)
  → temp file on disk
  → headless Chrome (PrintToPDF API)
  → .pdf file
```

Chrome is used instead of a pure-Rust PDF library because it handles font rendering, line-breaking, page-break heuristics, and complex HTML/CSS layout automatically.

### PDF merge pipeline

```
PDF files (binary)
  → lopdf (load each file, renumber object IDs to avoid collisions)
  → collect all page objects and non-structural resources
  → build a fresh Pages root + Catalog from scratch
  → repoint each Page's /Parent to the new root
  → write with traditional xref table (Acrobat-compatible)
```

### PDF → Markdown pipeline

```
.pdf file
  → PDFium (read every character: position, font size, font name)
  → group characters into lines by y-coordinate
  → auto-detect heading thresholds from font size distribution
  → classify each line: Heading1/2/3/4, Code, Body
  → reconstruct paragraphs, list items, inline bold/code
  → .md file
```

---

## Project Structure

```
file-converter/
├── Cargo.toml              ← dependencies and build config
├── ebook-theme.json        ← compact ebook theme (13px body)
├── ebook-theme-big.json    ← large ebook theme (19px body)
└── src/
    ├── main.rs             ← CLI definition (clap) and dispatch
    ├── options.rs          ← ConvertOptions (partial) + ResolvedOptions (with defaults)
    ├── build_html.rs       ← CSS/HTML template builder
    ├── md_to_pdf.rs        ← single Markdown → PDF
    ├── merge_md_to_pdf.rs  ← multiple Markdown → one PDF
    ├── merge_pdf.rs        ← multiple PDF → one PDF (binary merge)
    └── pdf_to_md.rs        ← PDF → Markdown (layout-aware)
```

---

## Dependencies

| Crate | Purpose |
|---|---|
| `clap` | CLI argument parsing (derive API) |
| `anyhow` | Error propagation with context |
| `serde` + `serde_json` | JSON config deserialization |
| `pulldown-cmark` | CommonMark-compliant Markdown → HTML |
| `headless_chrome` | Drive Chrome via CDP for HTML → PDF |
| `pdfium-render` | Per-character font size extraction from PDF |
| `lopdf` | Binary PDF page merging |

---

## Known Limitations

**Markdown → PDF**
- Chrome must be installed; no fallback renderer
- Images referenced from Markdown must use absolute paths or be in the same directory
- Tables render without outer borders (only horizontal row dividers)

**PDF → Markdown**
- Markdown pipe tables cannot be recovered — PDFs store no column metadata
- Images, charts, and diagrams are silently skipped (text only)
- Hyperlinks are not reconstructed — visible URL text is captured but `[text](url)` links are lost
- Multi-column layouts and footnotes may produce garbled output

**PDF merge**
- Bookmarks/outlines from source PDFs are not merged into the output
- Encrypted PDFs cannot be merged
