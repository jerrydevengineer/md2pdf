use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use anyhow::{Context, Result, bail};
use lopdf::{Dictionary, Document, Object, ObjectId};
use lopdf::xref::XrefType;

pub fn merge_pdf(inputs: &[PathBuf], output: &Path) -> Result<()> {
    if inputs.is_empty() {
        bail!("at least one input PDF is required");
    }

    let mut max_id: u32 = 1;
    let mut page_ids:    Vec<ObjectId>               = Vec::new();
    let mut all_objects: BTreeMap<ObjectId, Object>  = BTreeMap::new();

    for path in inputs {
        let mut doc = Document::load(path)
            .with_context(|| format!("cannot open PDF: {}", path.display()))?;

        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;

        for (_, page_id) in doc.get_pages() {
            page_ids.push(page_id);
        }

        for (id, obj) in doc.objects {
            match obj.type_name().unwrap_or("") {
                "Catalog" | "Pages" | "Outlines" | "Outline" => {}
                _ => { all_objects.insert(id, obj); }
            }
        }
    }

    if page_ids.is_empty() {
        bail!("no pages found in input PDFs");
    }

    let mut merged = Document::with_version("1.5");

    // Use a traditional xref table (not a cross-reference stream).
    // Document::with_version() defaults to CrossReferenceStream, which lopdf
    // writes without the required object-0 free-list entry. Adobe Acrobat
    // rejects that as a damaged file (Error 14). CrossReferenceTable produces
    // the same format as Chrome PDFs and is universally accepted.
    merged.reference_table.cross_reference_type = XrefType::CrossReferenceTable;

    merged.objects.extend(all_objects);

    // Set max_id to the actual highest source object ID BEFORE calling
    // add_object(). Without this, add_object() starts at 1 and silently
    // overwrites the first source objects, destroying page 1.
    merged.max_id = merged.objects.keys().map(|(id, _)| *id).max().unwrap_or(0);

    // Build a fresh flat Pages root.
    let mut pages_dict = Dictionary::new();
    pages_dict.set("Type",  Object::Name(b"Pages".to_vec()));
    pages_dict.set("Count", Object::Integer(page_ids.len() as i64));
    pages_dict.set("Kids",  Object::Array(
        page_ids.iter().map(|id| Object::Reference(*id)).collect(),
    ));
    let pages_id = merged.add_object(Object::Dictionary(pages_dict));

    // Point every leaf Page's /Parent to the new root.
    for &page_id in &page_ids {
        if let Ok(Object::Dictionary(ref mut dict)) = merged.get_object_mut(page_id) {
            dict.set("Parent", pages_id);
        }
    }

    // Build a fresh Catalog.
    let mut catalog_dict = Dictionary::new();
    catalog_dict.set("Type",  Object::Name(b"Catalog".to_vec()));
    catalog_dict.set("Pages", Object::Reference(pages_id));
    let catalog_id = merged.add_object(Object::Dictionary(catalog_dict));

    merged.trailer.set("Root", catalog_id);
    merged.max_id = merged.objects.len() as u32;
    merged.renumber_objects();
    merged.adjust_zero_pages();

    merged.save(output)
        .with_context(|| format!("cannot write {}", output.display()))?;

    println!(
        "PDF written → {} ({} file(s) merged, {} page(s) total)",
        output.display(),
        inputs.len(),
        page_ids.len()
    );

    Ok(())
}
