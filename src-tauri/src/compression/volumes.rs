use std::fs::File;
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};

use super::{error, CheckedReader};
use crate::services::filesystem::{path_to_string, unique_child_path};
use crate::services::job::Job;
use crate::types::CommandResult;

fn part(base: &Path, number: u64) -> PathBuf {
    let mut path = base.as_os_str().to_owned();
    path.push(format!(".{number:03}"));
    PathBuf::from(path)
}

// Raw numbered parts are compatible with split-file readers. Publish .001 last.
pub fn split(
    output: &Path,
    mib: u64,
    encode: impl FnOnce(&mut File) -> CommandResult<()>,
    job: Job<'_>,
) -> CommandResult<Vec<String>> {
    let size = mib
        .checked_mul(1024 * 1024)
        .filter(|s| *s > 0)
        .ok_or("Invalid split size")?;
    let dir = output.parent().ok_or("Invalid output")?;
    let mut archive = tempfile::tempfile_in(dir).map_err(error)?;
    encode(&mut archive)?;
    let count = archive.stream_position().map_err(error)?.div_ceil(size);
    archive.rewind().map_err(error)?;
    let mut base = output.to_owned();
    let mut suffix = 1;
    while (1..=count + 1).any(|i| part(&base, i).exists()) {
        let stem = output.file_stem().unwrap_or_default().to_string_lossy();
        base = unique_child_path(dir, &format!("{stem} ({suffix})"), "zip", false);
        suffix += 1;
    }
    let mut parts = Vec::new();
    for i in 1..=count {
        job.check()?;
        let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(error)?;
        io::copy(
            &mut CheckedReader((&mut archive).take(size), job),
            &mut temp,
        )
        .map_err(error)?;
        parts.push((temp, part(&base, i)));
    }
    job.check()?;
    let outputs = parts.iter().map(|(_, p)| path_to_string(p)).collect();
    for (temp, name) in parts.into_iter().rev() {
        temp.persist_noclobber(name).map_err(error)?;
    }
    Ok(outputs)
}

pub fn join(path: &Path, job: Job<'_>) -> CommandResult<File> {
    let base = path.with_extension("");
    let mut out = tempfile::tempfile().map_err(error)?;
    for i in 1.. {
        let next = part(&base, i);
        if !next.try_exists().map_err(error)? {
            break;
        }
        let input = File::open(next).map_err(error)?;
        io::copy(&mut CheckedReader(input, job), &mut out).map_err(error)?;
    }
    out.rewind().map_err(error)?;
    Ok(out)
}
