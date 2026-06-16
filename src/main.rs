mod build_html;
mod md_to_pdf;
mod merge_md_to_pdf;
mod merge_pdf;
mod options;
mod pdf_to_md;

use std::path::PathBuf;
use anyhow::Result;
use clap::{Parser, Subcommand};

use options::{ConvertOptions, ResolvedOptions};

// ── CLI definition ────────────────────────────────────────────────────────────

#[derive(Parser)]
#[command(
    name    = "file-converter",
    version = "0.1.0",
    about   = "Convert Markdown ↔ PDF with custom styling",
    long_about = "
Examples:
  file-converter md2pdf README.md README.pdf
  file-converter md2pdf README.md README.pdf --config theme.json
  file-converter pdf2md report.pdf report.md
  file-converter pdf2md report.pdf report.md --config thresholds.json
"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Convert a Markdown file to a styled PDF
    Md2pdf {
        /// Input Markdown file
        input: PathBuf,

        /// Output PDF file
        output: PathBuf,

        /// Optional JSON config file (font sizes, colors, page layout, etc.)
        #[arg(short, long, value_name = "FILE")]
        config: Option<PathBuf>,
    },

    /// Merge multiple Markdown files into a single styled PDF
    Merge2pdf {
        /// Input Markdown files (one or more), merged in the order given
        #[arg(num_args(1..), required = true)]
        inputs: Vec<PathBuf>,

        /// Output PDF file
        #[arg(short, long, value_name = "FILE")]
        output: PathBuf,

        /// Optional JSON config file (font sizes, colors, page layout, etc.)
        #[arg(short, long, value_name = "FILE")]
        config: Option<PathBuf>,
    },

    /// Merge multiple existing PDF files into one
    MergePdf {
        /// Input PDF files (merged in the order given)
        #[arg(num_args(1..), required = true)]
        inputs: Vec<PathBuf>,

        /// Output PDF file
        #[arg(short, long, value_name = "FILE")]
        output: PathBuf,
    },

    /// Convert a PDF file to Markdown (layout-aware heading detection)
    Pdf2md {
        /// Input PDF file
        input: PathBuf,

        /// Output Markdown file
        output: PathBuf,

        /// Optional JSON config file (heading thresholds h1_min_pt, h2_min_pt, h3_min_pt)
        #[arg(short, long, value_name = "FILE")]
        config: Option<PathBuf>,
    },
}

// ── Entry point ───────────────────────────────────────────────────────────────

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Md2pdf { input, output, config } => {
            let raw_opts = load_opts(config.as_deref())?;
            let opts = ResolvedOptions::from(raw_opts);
            md_to_pdf::md_to_pdf(&input, &output, &opts)?;
        }

        Command::Merge2pdf { inputs, output, config } => {
            let raw_opts = load_opts(config.as_deref())?;
            let opts = ResolvedOptions::from(raw_opts);
            merge_md_to_pdf::merge_md_to_pdf(&inputs, &output, &opts)?;
        }

        Command::MergePdf { inputs, output } => {
            merge_pdf::merge_pdf(&inputs, &output)?;
        }

        Command::Pdf2md { input, output, config } => {
            let raw_opts = load_opts(config.as_deref())?;
            let opts = ResolvedOptions::from(raw_opts);
            pdf_to_md::pdf_to_md(&input, &output, &opts)?;
        }
    }

    Ok(())
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn load_opts(config: Option<&std::path::Path>) -> Result<ConvertOptions> {
    match config {
        Some(path) => ConvertOptions::load(path),
        None => Ok(ConvertOptions::default()),
    }
}
