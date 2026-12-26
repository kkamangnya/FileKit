use std::collections::{HashMap, HashSet};
use std::path::Path;

use lopdf::{dictionary, Document, Object, ObjectId, Stream};

use crate::file_ops::paths::validate_input_paths;
use crate::services::filesystem::{
    file_stem, output_stem, path_to_string, protect_inputs, unique_child_path, write_output,
};
use crate::services::job::Job;
use crate::types::{CommandResult, OperationSummary, PdfMergeOptions, PdfSplitOptions};

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn load(path: &Path) -> CommandResult<Document> {
    let doc = Document::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if doc.is_encrypted() {
        return Err("Encrypted PDFs are not supported".into());
    }
    Ok(doc)
}

// Allocate fresh IDs per source and copy only the objects reachable from selected pages.
// References between pages outside the requested range must not bring back excluded pages.
fn remap(
    value: &mut Object,
    source: &Document,
    out: &mut Document,
    ids: &mut HashMap<ObjectId, ObjectId>,
    queue: &mut Vec<ObjectId>,
    depth: usize,
) -> CommandResult<()> {
    if depth > 128 {
        return Err("PDF nesting limit exceeded".into());
    }
    match value {
        Object::Reference(id) => {
            if let Some(new) = ids.get(id) {
                *id = *new;
                return Ok(());
            }
            let old = *id;
            let Some(obj) = source.objects.get(&old) else {
                *value = Object::Null;
                return Ok(());
            };
            if obj
                .type_name()
                .is_ok_and(|kind| matches!(kind, b"Page" | b"Pages" | b"Catalog"))
            {
                *value = Object::Null;
            } else {
                *id = out.new_object_id();
                ids.insert(old, *id);
                queue.push(old);
            }
        }
        Object::Array(values) => {
            for item in values {
                remap(item, source, out, ids, queue, depth + 1)?;
            }
        }
        Object::Dictionary(_) | Object::Stream(_) => {
            let dict = match value {
                Object::Stream(stream) => &mut stream.dict,
                _ => value.as_dict_mut().map_err(error)?,
            };
            for (_, item) in dict.iter_mut() {
                remap(item, source, out, ids, queue, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

struct Pages {
    doc: Document,
    root: ObjectId,
    kids: Vec<Object>,
}

impl Pages {
    fn new() -> Self {
        let mut doc = Document::with_version("1.7");
        let root = doc.new_object_id();
        Self {
            doc,
            root,
            kids: Vec::new(),
        }
    }

    fn append(&mut self, source: &Document, pages: &[ObjectId], job: Job<'_>) -> CommandResult<()> {
        let mut ids = HashMap::new();
        let mut queue = Vec::new();
        for &id in pages {
            let next = self.doc.new_object_id();
            ids.insert(id, next);
            self.kids.push(next.into());
        }
        for &id in pages {
            job.check()?;
            let mut page = source.get_dictionary(id).map_err(error)?.clone();
            let mut visited = HashSet::new();
            let mut ancestor = id;
            while let Ok(parent) = source
                .get_dictionary(ancestor)
                .and_then(|d| d.get(b"Parent"))
                .and_then(Object::as_reference)
            {
                if !visited.insert(parent) {
                    return Err("Circular PDF page tree".into());
                }
                let dict = source.get_dictionary(parent).map_err(error)?;
                for key in ["MediaBox", "CropBox", "Resources", "Rotate"] {
                    if !page.has(key.as_bytes()) {
                        if let Ok(value) = dict.get(key.as_bytes()) {
                            page.set(key, value.clone());
                        }
                    }
                }
                ancestor = parent;
            }
            page.remove(b"Parent");
            let mut value = Object::Dictionary(page);
            remap(&mut value, source, &mut self.doc, &mut ids, &mut queue, 0)?;
            value.as_dict_mut().map_err(error)?.set("Parent", self.root);
            self.doc.set_object(ids[&id], value);
        }
        while let Some(id) = queue.pop() {
            job.check()?;
            let mut obj = source.objects[&id].clone();
            remap(&mut obj, source, &mut self.doc, &mut ids, &mut queue, 0)?;
            self.doc.set_object(ids[&id], obj);
        }
        Ok(())
    }

    fn image(&mut self, path: &Path) -> CommandResult<()> {
        let mut decoder = image::ImageReader::open(path)
            .map_err(error)?
            .into_decoder()
            .map_err(error)?;
        let orientation = image::ImageDecoder::orientation(&mut decoder).ok();
        let mut image = image::DynamicImage::from_decoder(decoder).map_err(error)?;
        if let Some(value) = orientation {
            image.apply_orientation(value);
        }
        let (width, height) = (image.width(), image.height());
        let mut pixels = image.into_rgba8();
        for p in pixels.pixels_mut() {
            let alpha = u16::from(p[3]);
            for channel in &mut p.0[..3] {
                *channel = ((u16::from(*channel) * alpha + 255 * (255 - alpha)) / 255) as u8;
            }
        }
        let rgb = image::DynamicImage::ImageRgba8(pixels).into_rgb8();
        let mut stream = Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => width, "Height" => height,
                "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
            },
            rgb.into_raw(),
        );
        stream.compress().map_err(error)?;
        let photo = self.doc.add_object(stream);
        let scale = (14400.0 / f64::from(width.max(height))).min(0.75);
        let (w, h) = (
            (f64::from(width) * scale).max(1.0),
            (f64::from(height) * scale).max(1.0),
        );
        let content = self.doc.add_object(Stream::new(
            dictionary! {},
            format!("q {w:.4} 0 0 {h:.4} 0 0 cm /Photo Do Q").into_bytes(),
        ));
        let id = self.doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => self.root,
            "MediaBox" => vec![0.into(), 0.into(), w.into(), h.into()],
            "Resources" => dictionary! { "XObject" => dictionary! { "Photo" => photo } },
            "Contents" => content,
        });
        self.kids.push(id.into());
        Ok(())
    }

    fn save(mut self, path: &Path, overwrite: bool, job: Job<'_>) -> CommandResult<()> {
        if self.kids.is_empty() {
            return Err("No pages found".into());
        }
        self.doc.set_object(
            self.root,
            dictionary! {
                "Type" => "Pages", "Count" => self.kids.len() as i64, "Kids" => self.kids,
            },
        );
        let catalog = self
            .doc
            .add_object(dictionary! { "Type" => "Catalog", "Pages" => self.root });
        self.doc.trailer.set("Root", catalog);
        self.doc.compress();
        job.check()?;
        write_output(path, overwrite, |file| {
            self.doc.save_to(file).map_err(error)?;
            job.check()
        })
    }
}

pub fn merge_pdfs(
    paths: Vec<String>,
    options: PdfMergeOptions,
    job: Job<'_>,
) -> CommandResult<OperationSummary> {
    let inputs = validate_input_paths(&paths)?;
    let dir = options
        .output_dir
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(Path::new)
        .or_else(|| inputs[0].parent())
        .ok_or("Choose an output folder")?;
    let stem = output_stem(options.output_name.as_deref(), "merged", "pdf");
    let output = unique_child_path(dir, stem, "pdf", options.overwrite);
    protect_inputs(&output, &inputs)?;
    let mut result = Pages::new();
    for (index, path) in inputs.iter().enumerate() {
        job.check()?;
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        {
            let doc = load(path)?;
            let pages = doc.page_iter().collect::<Vec<_>>();
            if pages.is_empty() {
                return Err(format!("No pages: {}", path.display()));
            }
            result.append(&doc, &pages, job)?;
        } else {
            result.image(path)?;
        }
        job.item(index, inputs.len(), "Combining pages");
    }
    let count = result.kids.len();
    result.save(&output, options.overwrite, job)?;
    Ok(job.success(
        format!("Created PDF · {count} pages"),
        vec![path_to_string(&output)],
        vec![],
    ))
}

/// Recompress unfiltered streams and omit unreferenced objects without
/// rasterizing pages. Keep the original when a rewrite would be larger.
pub fn optimize_pdfs(
    paths: Vec<String>,
    output_dir: Option<String>,
    job: Job<'_>,
) -> CommandResult<OperationSummary> {
    let inputs = validate_input_paths(&paths)?;
    let mut outputs = Vec::new();
    let mut logs = Vec::new();
    let mut saved = 0_u64;
    for (i, path) in inputs.iter().enumerate() {
        job.check()?;
        let mut doc = load(path)?;
        let original = path.metadata().map_err(error)?.len();
        let dir = output_dir
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(Path::new)
            .or_else(|| path.parent())
            .ok_or("Choose an output folder")?;
        crate::services::filesystem::ensure_dir(dir)?;
        let stem = format!("{}-optimized", file_stem(path, "document"));
        let target = unique_child_path(dir, &stem, "pdf", false);
        let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(error)?;
        doc.prune_objects();
        doc.compress();
        doc.save_to(temp.as_file_mut()).map_err(error)?;
        let size = temp.as_file().metadata().map_err(error)?.len();
        job.check()?;
        if size < original {
            temp.persist_noclobber(&target).map_err(error)?;
            outputs.push(path_to_string(&target));
            saved += original - size;
        } else {
            logs.push(format!("Already compact: {}", path.display()));
        }
        job.item(i, inputs.len(), "Optimizing PDF");
    }
    Ok(job.success(
        format!("{} PDFs optimized · {saved} bytes saved", outputs.len()),
        outputs,
        logs,
    ))
}

fn ranges(options: &PdfSplitOptions, count: usize) -> CommandResult<Vec<(usize, usize)>> {
    if count == 0 {
        return Err("No pages found".into());
    }
    if options.split_mode == "pages" {
        return Ok((1..=count).map(|p| (p, p)).collect());
    }
    let input = options.page_ranges.as_deref().unwrap_or_default();
    if options.split_mode != "ranges" || input.is_empty() {
        return Err("Enter page ranges, e.g. 1-3, 5".into());
    }
    let mut seen = HashSet::new();
    input
        .iter()
        .map(|range| {
            let (a, b) = range.split_once('-').unwrap_or((range, range));
            let parse = |s: &str| {
                s.trim()
                    .parse::<usize>()
                    .map_err(|_| format!("Invalid page range: {range}"))
            };
            let pair = (parse(a)?, parse(b)?);
            if pair.0 == 0 || pair.0 > pair.1 || pair.1 > count || !seen.insert(pair) {
                return Err(format!(
                    "Invalid or repeated page range: {range} (1–{count})"
                ));
            }
            Ok(pair)
        })
        .collect()
}

pub fn split_pdf(
    path: String,
    options: PdfSplitOptions,
    job: Job<'_>,
) -> CommandResult<OperationSummary> {
    let input = Path::new(&path);
    let doc = load(input)?;
    let pages: Vec<_> = doc.page_iter().collect();
    let ranges = ranges(&options, pages.len())?;
    let dir = options
        .output_dir
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(Path::new)
        .or_else(|| input.parent())
        .ok_or("Choose an output folder")?;
    let stem = file_stem(input, "document");
    let mut outputs = Vec::new();
    for (i, &(first, last)) in ranges.iter().enumerate() {
        job.check()?;
        let suffix = if first == last {
            format!("{first:03}")
        } else {
            format!("{first:03}-{last:03}")
        };
        let output = unique_child_path(dir, &format!("{stem}_{suffix}"), "pdf", options.overwrite);
        let mut result = Pages::new();
        result.append(&doc, &pages[first - 1..last], job)?;
        result.save(&output, options.overwrite, job)?;
        outputs.push(path_to_string(&output));
        job.item(i, ranges.len(), "Splitting PDF");
    }
    Ok(job.success(format!("Created {} PDFs", outputs.len()), outputs, vec![]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;

    #[test]
    fn pdf_images_merge_and_ranges_keep_page_order() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let paths: Vec<_> = [100, 200, 300]
            .into_iter()
            .map(|w| {
                let path = dir.join(format!("{w}.png"));
                image::RgbImage::new(w, 50).save(&path).unwrap();
                path_to_string(&path)
            })
            .collect();
        let state = AppState::default();
        let job = Job::test(&state);
        let opts = PdfMergeOptions {
            output_dir: None,
            output_name: Some("목록.pdf".into()),
            overwrite: false,
        };
        let pdf = merge_pdfs(paths, opts.clone(), job)
            .unwrap()
            .output_paths
            .remove(0);
        assert!(pdf.ends_with("목록.pdf"));
        let opts_split = PdfSplitOptions {
            output_dir: None,
            split_mode: "ranges".into(),
            page_ranges: Some(vec!["2-3".into(), "1".into()]),
            overwrite: false,
        };
        let split = split_pdf(pdf, opts_split, job).unwrap();
        let result = merge_pdfs(split.output_paths, opts, job).unwrap();
        let doc = load(Path::new(&result.output_paths[0])).unwrap();
        let widths: Vec<_> = doc
            .page_iter()
            .map(|id| {
                doc.get_dictionary(id)
                    .unwrap()
                    .get(b"MediaBox")
                    .unwrap()
                    .as_array()
                    .unwrap()[2]
                    .as_float()
                    .unwrap() as u32
            })
            .collect();
        assert_eq!(widths, [150, 225, 75]);
    }

    #[test]
    fn rejects_invalid_ranges_before_writing() {
        for range in ["0", "9", "3-2", "2--4", "1-", "one"] {
            let opts = PdfSplitOptions {
                output_dir: None,
                split_mode: "ranges".into(),
                page_ranges: Some(vec![range.into()]),
                overwrite: false,
            };
            assert!(ranges(&opts, 5).is_err());
        }
    }
}
