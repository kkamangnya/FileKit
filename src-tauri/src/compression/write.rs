use flate2::{write::GzEncoder, Compression};
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;

use super::{error, volumes, CheckedReader};
use crate::file_ops::paths::validate_input_paths;
use crate::services::filesystem::{
    ensure_dir, file_name, file_stem, output_dir_or_current, output_stem, path_to_string,
    protect_inputs, unique_child_path, write_output,
};
use crate::services::job::Job;
use crate::types::{CommandResult, CompressionOptions, OperationSummary};

struct Entry {
    source: PathBuf,
    name: String,
}

fn collect(paths: &[PathBuf], preserve: bool, job: Job<'_>) -> CommandResult<Vec<Entry>> {
    let mut seen = HashSet::new();
    let mut names = HashSet::new();
    let mut files = Vec::new();
    for input in paths {
        for entry in WalkDir::new(input).follow_root_links(false) {
            job.check()?;
            let entry = entry.map_err(error)?;
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.into_path();
            if !seen.insert(path.canonicalize().map_err(error)?) {
                continue;
            }
            let mut name = file_name(&path, "file");
            if preserve && path != *input {
                let relative = path.strip_prefix(input).map_err(error)?;
                name = format!(
                    "{}/{}",
                    file_name(input, "folder"),
                    relative.to_string_lossy().replace('\\', "/")
                );
            }
            let base = name.clone();
            let mut n = 1;
            while !names.insert(name.to_lowercase()) {
                let original = Path::new(&base);
                let ext = original
                    .extension()
                    .map(|x| format!(".{}", x.to_string_lossy()))
                    .unwrap_or_default();
                let leaf = format!("{} ({n}){ext}", file_stem(original, "file"));
                name = original
                    .with_file_name(leaf)
                    .to_string_lossy()
                    .replace('\\', "/");
                n += 1;
            }
            files.push(Entry { source: path, name });
        }
    }
    if files.is_empty() {
        return Err("No files found to compress".into());
    }
    Ok(files)
}

pub fn compress(
    paths: Vec<String>,
    options: CompressionOptions,
    job: Job<'_>,
) -> CommandResult<OperationSummary> {
    let inputs = validate_input_paths(&paths)?;
    let password = options.password.as_deref().filter(|p| !p.is_empty());
    if options.format != "zip" && (password.is_some() || options.split_size_mb.is_some()) {
        return Err("Password and volume options require ZIP".into());
    }
    let ext = match options.format.as_str() {
        "zip" => "zip",
        "7z" => "7z",
        "tar" => "tar",
        "gz" if inputs.len() == 1 && inputs[0].is_file() => "gz",
        "gz" => "tar.gz",
        _ => return Err("Unknown archive format".into()),
    };
    let files = collect(&inputs, options.preserve_paths, job)?;
    let dir = output_dir_or_current(options.output_dir.as_deref())?;
    ensure_dir(&dir)?;
    let fallback = if ext == "gz" {
        file_name(&inputs[0], "filekit-archive")
    } else {
        file_stem(&inputs[0], "filekit-archive")
    };
    let name = output_stem(options.output_name.as_deref(), &fallback, ext);
    let output = unique_child_path(&dir, name, ext, options.overwrite);
    if output.exists() {
        let sources: Vec<_> = files.iter().map(|e| e.source.clone()).collect();
        protect_inputs(&output, &sources)?;
    }
    let encode = |out: &mut File| -> CommandResult<()> {
        let source = |item: &Entry| {
            File::open(&item.source)
                .map(|f| CheckedReader(f, job))
                .map_err(|e| format!("{}: {e}", item.source.display()))
        };
        match ext {
            "zip" => {
                let mut writer = zip::ZipWriter::new(out);
                for (i, item) in files.iter().enumerate() {
                    job.check()?;
                    let mut reader = source(item)?;
                    let mut opts = SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated)
                        .large_file(reader.0.metadata().map_err(error)?.len() >= u32::MAX as u64);
                    if let Some(password) = password {
                        opts = opts.with_aes_encryption(zip::AesMode::Aes256, password);
                    }
                    writer.start_file(&item.name, opts).map_err(error)?;
                    io::copy(&mut reader, &mut writer).map_err(error)?;
                    job.item(i, files.len(), "Creating ZIP");
                }
                writer.finish().map_err(error)?;
            }
            "7z" => {
                let mut writer = sevenz_rust2::ArchiveWriter::new(out).map_err(error)?;
                for (i, item) in files.iter().enumerate() {
                    let entry = sevenz_rust2::ArchiveEntry::new_file(&item.name);
                    writer
                        .push_archive_entry(entry, Some(source(item)?))
                        .map_err(error)?;
                    job.item(i, files.len(), "Creating 7Z");
                }
                writer.finish().map_err(error)?;
            }
            "gz" => {
                let mut writer = flate2::GzBuilder::new()
                    .filename(files[0].name.as_bytes())
                    .write(out, Compression::default());
                io::copy(&mut source(&files[0])?, &mut writer).map_err(error)?;
                writer.finish().map_err(error)?;
            }
            "tar.gz" => {
                let mut gzip = GzEncoder::new(out, Compression::default());
                write_tar(&mut gzip, &files, job)?;
                gzip.finish().map_err(error)?;
            }
            _ => write_tar(out, &files, job)?,
        }
        job.check()
    };
    let outputs = if let Some(mib) = options.split_size_mb {
        volumes::split(&output, mib, encode, job)?
    } else {
        write_output(&output, options.overwrite, encode)?;
        vec![path_to_string(&output)]
    };
    Ok(job.success(
        format!("Created {}", outputs[0]),
        outputs,
        files
            .iter()
            .take(160)
            .map(|e| format!("Added {}", e.name))
            .collect(),
    ))
}

fn write_tar(writer: impl Write, files: &[Entry], job: Job<'_>) -> CommandResult<()> {
    let mut tar = tar::Builder::new(writer);
    for (i, item) in files.iter().enumerate() {
        job.check()?;
        let mut file = File::open(&item.source).map_err(error)?;
        tar.append_file(&item.name, &mut file).map_err(error)?;
        job.item(i, files.len(), "Creating TAR");
    }
    tar.finish().map_err(error)
}
