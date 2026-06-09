use std::fs;
use std::path::Path;
use anyhow::{Context, Result};
use headless_chrome::{Browser, LaunchOptions};
use headless_chrome::types::PrintToPdfOptions;
use pulldown_cmark::{html, Options, Parser};

use crate::build_html::{build_html, mm_to_inches, page_dimensions_inches};
use crate::options::ResolvedOptions;

pub fn merge_md_to_pdf(inputs: &[std::path::PathBuf], output: &Path, opts: &ResolvedOptions) -> Result<()> {
    // 1. Convert each markdown file to an HTML fragment
    let fragments: Vec<String> = inputs
        .iter()
        .map(|path| {
            let markdown = fs::read_to_string(path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            let mut fragment = String::with_capacity(markdown.len() * 2);
            let parser = Parser::new_ext(&markdown, Options::all());
            html::push_html(&mut fragment, parser);
            Ok(fragment)
        })
        .collect::<Result<_>>()?;

    // 2. Join fragments with page-break divs between them
    let body = fragments.join(r#"<div class="page-break"></div>"#);

    // 3. Wrap in full HTML document
    let full_html = build_html(&body, opts);

    // 4. Write to temp file for Chrome to load via file:// URL
    let tmp = std::env::temp_dir().join("file-converter-merge-tmp.html");
    fs::write(&tmp, &full_html)
        .context("cannot write temporary HTML file")?;

    let file_url = format!(
        "file:///{}",
        tmp.to_string_lossy().replace('\\', "/")
    );

    // 5. Launch headless Chrome
    let browser = Browser::new(LaunchOptions {
        headless: true,
        sandbox: false,
        ..Default::default()
    })
    .context("failed to launch Chrome — is Google Chrome installed?")?;

    let tab = browser.new_tab().context("cannot open new tab")?;

    tab.navigate_to(&file_url)
        .context("Chrome could not load the temporary HTML file")?;

    tab.wait_until_navigated()
        .context("page did not finish loading")?;

    // 6. Build Chrome PDF options
    let (paper_w, paper_h) = page_dimensions_inches(&opts.page_size);

    let pdf_options = PrintToPdfOptions {
        landscape:             Some(false),
        display_header_footer: Some(false),
        print_background:      Some(true),
        scale:                 Some(1.0),
        paper_width:           Some(paper_w),
        paper_height:          Some(paper_h),
        margin_top:            Some(mm_to_inches(&opts.margin_top)),
        margin_bottom:         Some(mm_to_inches(&opts.margin_bottom)),
        margin_left:           Some(mm_to_inches(&opts.margin_left)),
        margin_right:          Some(mm_to_inches(&opts.margin_right)),
        ..Default::default()
    };

    // 7. Print to PDF bytes
    let pdf_bytes = tab
        .print_to_pdf(Some(pdf_options))
        .context("Chrome PDF printing failed")?;

    // 8. Write output
    fs::write(output, pdf_bytes)
        .with_context(|| format!("cannot write {}", output.display()))?;

    let _ = fs::remove_file(&tmp);

    println!("PDF written → {} ({} file(s) merged)", output.display(), inputs.len());
    Ok(())
}
