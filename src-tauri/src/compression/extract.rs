use flate2::read::MultiGzDecoder;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use super::{error, volumes, CheckedReader};
use crate::services::filesystem::{
    ensure_dir, file_stem, path_to_string, protect_inputs, unique_existing_path, write_output,
};
use crate::services::job::Job;
use crate::types::{CommandResult, ExtractOptions, OperationSummary};

fn safe_relative(name: &str) -> CommandResult<PathBuf> {
    let normalized = name.replace('\\', "/");
    let mut path = PathBuf::new();
    for part in Path::new(&normalized).components() {
        match part {
            Component::CurDir => continue,
            Component::Normal(value) => {
                let text = value.to_string_lossy();
                let stem = text
                    .split('.')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_uppercase();
                if text.contains([':', '\0'])
                    || text.ends_with([' ', '.'])
                    || matches!(stem.as_str(), "NUL" | "CON" | "AUX" | "PRN")
                    || (stem.len() == 4
                        && (stem.starts_with("COM") || stem.starts_with("LPT"))
                        && stem.as_bytes()[3].is_ascii_digit())
                {
                    return Err(format!("Invalid archive name: {name}"));
                }
                path.push(value);
            }
            _ => return Err(format!("Invalid archive path: {name}")),
        }
    }
    Ok(path)
}

struct Destination<'a> {
    dir: PathBuf,
    root: PathBuf,
    input: PathBuf,
    overwrite: bool,
    paths: Vec<String>,
    job: Job<'a>,
}

impl Destination<'_> {
    fn write(&mut self, name: &str, directory: bool, data: &mut dyn Read) -> CommandResult<()> {
        self.job.check()?;
        let relative = safe_relative(name)?;
        let mut parent = self.dir.clone();
        let dirs = if directory {
            relative.as_path()
        } else {
            relative.parent().ok_or("Missing filename")?
        };
        for part in dirs {
            parent.push(part);
            ensure_dir(&parent)?;
            if !parent
                .canonicalize()
                .map_err(error)?
                .starts_with(&self.root)
            {
                return Err("Archive points outside the output directory".into());
            }
        }
        if directory {
            return Ok(());
        }
        let target = parent.join(relative.file_name().ok_or("Missing filename")?);
        let target = unique_existing_path(&target, self.overwrite);
        protect_inputs(&target, std::slice::from_ref(&self.input))?;
        write_output(&target, self.overwrite, |file| {
            io::copy(&mut CheckedReader(data, self.job), file).map_err(error)?;
            self.job.check()
        })?;
        self.paths.push(path_to_string(&target));
        Ok(())
    }

    fn untar(&mut self, reader: impl Read) -> CommandResult<()> {
        let mut tar = tar::Archive::new(reader);
        for entry in tar.entries().map_err(error)? {
            let mut entry = entry.map_err(error)?;
            let kind = entry.header().entry_type();
            if !kind.is_file() && !kind.is_dir() {
                continue;
            }
            let name = entry.path().map_err(error)?.to_string_lossy().into_owned();
            self.write(&name, kind.is_dir(), &mut entry)?;
        }
        Ok(())
    }
}

pub fn extract(
    path: String,
    options: ExtractOptions,
    job: Job<'_>,
) -> CommandResult<OperationSummary> {
    let input = PathBuf::from(path);
    let lower = input
        .file_name()
        .ok_or("Select an archive")?
        .to_string_lossy()
        .to_lowercase();
    let split = lower.ends_with(".zip.001");
    let file = if split {
        volumes::join(&input, job)?
    } else {
        File::open(&input).map_err(error)?
    };
    let stem = file_stem(&input, "extracted");
    let dir = options
        .output_dir
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if lower.ends_with(".gz") && !lower.ends_with(".tar.gz") {
                input.parent().unwrap_or_else(|| Path::new(".")).to_owned()
            } else {
                let default_dir = input.with_file_name(stem.clone());
                if default_dir.is_file() {
                    input.with_file_name(format!("{stem}-extracted"))
                } else {
                    default_dir
                }
            }
        });
    ensure_dir(&dir)?;
    let mut dest = Destination {
        root: dir.canonicalize().map_err(error)?,
        dir,
        input,
        overwrite: options.overwrite,
        paths: Vec::new(),
        job,
    };
    let password = options.password.as_deref().filter(|p| !p.is_empty());
    if lower.ends_with(".7z") {
        let mut archive = sevenz_rust2::ArchiveReader::new_with_memory_limit(
            file,
            sevenz_rust2::Password::empty(),
            256 * 1024,
        )
        .map_err(error)?;
        let total = archive.archive().files.len();
        let mut i = 0;
        let result = archive.for_each_entries(|entry, data| {
            if !entry.is_anti_item() {
                dest.write(entry.name(), entry.is_directory(), data)
                    .map_err(io::Error::other)?;
            }
            job.item(i, total.max(1), "Extracting 7Z");
            i += 1;
            Ok(true)
        });
        job.check()?;
        result.map_err(error)?;
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        dest.untar(MultiGzDecoder::new(file))?;
    } else if lower.ends_with(".tar") {
        dest.untar(file)?;
    } else if lower.ends_with(".gz") {
        let mut gzip = MultiGzDecoder::new(file);
        let original = gzip
            .header()
            .and_then(|h| h.filename())
            .and_then(|name| std::str::from_utf8(name).ok())
            .filter(|name| !name.is_empty() && !name.contains(['/', '\\']))
            .unwrap_or(&stem)
            .to_owned();
        dest.write(&original, false, &mut gzip)?;
    } else {
        let mut archive = zip::ZipArchive::new(file).map_err(error)?;
        let total = archive.len();
        for i in 0..total {
            let mut entry = match password {
                Some(p) => archive.by_index_decrypt(i, p.as_bytes()),
                None => archive.by_index(i),
            }
            .map_err(error)?;
            if entry.enclosed_name().is_none() || entry.is_symlink() {
                return Err(format!("Invalid ZIP entry: {}", entry.name()));
            }
            let name = entry.name().to_owned();
            dest.write(&name, entry.is_dir(), &mut entry)?;
            job.item(i, total, "Extracting ZIP");
        }
    }
    let logs = dest
        .paths
        .iter()
        .take(160)
        .map(|p| format!("Extracted {p}"))
        .collect();
    Ok(job.success(
        format!("Extracted archive to {}", dest.dir.display()),
        dest.paths,
        logs,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_relative_file_paths() {
        for name in [
            "../a", "a/../b", "/root", "a\\..\\b", "a:x", "C:/a", "CON.txt", "foo. /b",
        ] {
            assert!(safe_relative(name).is_err(), "{name}");
        }
        assert_eq!(
            safe_relative("자료/파일.txt").unwrap(),
            Path::new("자료/파일.txt")
        );
    }
}
