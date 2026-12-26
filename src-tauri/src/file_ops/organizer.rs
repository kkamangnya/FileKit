use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};
use walkdir::WalkDir;

use crate::file_ops::paths::validate_input_paths;
use crate::services::filesystem::{ensure_dir, path_to_string, unique_existing_path, write_output};
use crate::services::job::Job;
use crate::types::{CommandResult, OperationSummary, OrganizeOptions};

const MIB: u64 = 1024 * 1024;
const DEFAULT_LIMITS: &[u64] = &[1, 10, 100];

fn group_for(path: &Path, info: &fs::Metadata, options: &OrganizeOptions) -> CommandResult<String> {
    match options.mode.as_str() {
        "extension" => Ok(path
            .extension()
            .and_then(|e| e.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("no-extension")
            .to_ascii_lowercase()),
        "date" => {
            let format = match options.date_unit.as_deref().unwrap_or("day") {
                "year" => "%Y",
                "month" => "%Y-%m",
                "day" => "%Y-%m-%d",
                _ => return Err("Invalid date unit".into()),
            };
            let modified = info
                .modified()
                .map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(DateTime::<Local>::from(modified).format(format).to_string())
        }
        "size" => {
            let limits = options.size_limits_mib.as_deref().unwrap_or(DEFAULT_LIMITS);
            if limits.len() != 3
                || limits[0] == 0
                || limits.windows(2).any(|w| w[0] >= w[1])
                || limits[2] > u64::MAX / MIB
            {
                return Err("Enter three increasing positive MiB limits".into());
            }
            let i = limits.partition_point(|limit| info.len() / MIB >= *limit);
            let lower = if i == 0 { 0 } else { limits[i - 1] };
            Ok(match limits.get(i) {
                Some(upper) => format!("0{}_{lower}-{upper}MiB", i + 1),
                None => format!("04_{lower}MiB+"),
            })
        }
        _ => Err("Unsupported organization mode".into()),
    }
}

struct PlannedFile {
    path: PathBuf,
    group: String,
}

fn plan(
    paths: &[String],
    options: &OrganizeOptions,
    job: Job<'_>,
) -> CommandResult<Vec<PlannedFile>> {
    if options.output_dir.trim().is_empty() {
        return Err("Choose an output folder".into());
    }
    let output = Path::new(&options.output_dir);
    if output.is_file() {
        return Err("Output must be a directory".into());
    }
    let destination = output.canonicalize().ok();
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for input in validate_input_paths(paths)? {
        let depth = if options.recursive { usize::MAX } else { 1 };
        let mut walk = WalkDir::new(&input)
            .follow_root_links(false)
            .max_depth(depth)
            .into_iter();
        while let Some(entry) = walk.next() {
            job.check()?;
            let entry = entry.map_err(|e| e.to_string())?;
            if entry.file_type().is_symlink() {
                continue;
            }
            let path = entry.path();
            if entry.file_type().is_dir() {
                if destination
                    .as_ref()
                    .is_some_and(|dest| path.canonicalize().as_ref().ok() == Some(dest))
                {
                    if entry.depth() == 0 {
                        return Err("Select an output folder different from the input".into());
                    }
                    walk.skip_current_dir();
                }
                continue;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let key = path
                .canonicalize()
                .map_err(|e| format!("{}: {e}", path.display()))?;
            if !seen.insert(key) {
                continue;
            }
            let group = group_for(path, &entry.metadata().map_err(|e| e.to_string())?, options)?;
            files.push(PlannedFile {
                path: entry.into_path(),
                group,
            });
        }
    }
    if files.is_empty() {
        return Err("No regular files found to organize".into());
    }
    Ok(files)
}

pub fn organize_files(
    paths: Vec<String>,
    options: OrganizeOptions,
    preview: bool,
    job: Job<'_>,
) -> CommandResult<OperationSummary> {
    let files = plan(&paths, &options, job)?;
    if preview {
        let mut counts = BTreeMap::new();
        for file in &files {
            *counts.entry(&file.group).or_insert(0_usize) += 1;
        }
        return Ok(job.success(
            files.len().to_string(),
            vec![],
            counts
                .into_iter()
                .map(|(name, count)| format!("{name}  ·  {count}"))
                .collect(),
        ));
    }
    let dir = Path::new(&options.output_dir);
    ensure_dir(dir)?;
    let root = dir.canonicalize().map_err(|e| e.to_string())?;
    let sources: HashSet<_> = files
        .iter()
        .map(|f| f.path.canonicalize())
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let mut outputs = Vec::new();
    let mut logs = Vec::new();
    let mut written = HashSet::new();
    for (index, file) in files.iter().enumerate() {
        job.check()?;
        let group = dir.join(&file.group);
        ensure_dir(&group)?;
        let resolved = group.canonicalize().map_err(|e| e.to_string())?;
        if !resolved.starts_with(&root) || resolved == root {
            return Err(format!("Invalid destination: {}", group.display()));
        }
        let input = &file.path;
        let name = input.file_name().ok_or("Missing file name")?;
        let base = group.join(name);
        let allow_replace = options.overwrite
            && !written.contains(&path_to_string(&base).to_lowercase())
            && !base.canonicalize().is_ok_and(|p| sources.contains(&p));
        let target = unique_existing_path(&base, allow_replace);
        if options.preserve_original {
            write_output(&target, allow_replace, |out| {
                let mut source =
                    File::open(input).map_err(|e| format!("{}: {e}", input.display()))?;
                std::io::copy(&mut source, out).map_err(|e| e.to_string())?;
                if let Ok(time) = source.metadata().and_then(|m| m.modified()) {
                    out.set_times(FileTimes::new().set_modified(time))
                        .map_err(|e| e.to_string())?;
                }
                job.check()
            })?;
        } else {
            fs::rename(input, &target).map_err(|e| {
                format!(
                    "Cannot move {} to {}: {e}",
                    input.display(),
                    target.display()
                )
            })?;
        }
        written.insert(path_to_string(&target).to_lowercase());
        logs.push(format!("{} → {}", input.display(), target.display()));
        outputs.push(path_to_string(&target));
        job.item(index, files.len(), "Organizing files");
    }
    Ok(job.success(
        format!("Files organized by {}", options.mode),
        outputs,
        logs,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use chrono::TimeZone;

    fn options(mode: &str, output: &Path) -> OrganizeOptions {
        OrganizeOptions {
            mode: mode.into(),
            output_dir: path_to_string(output),
            overwrite: false,
            date_unit: None,
            size_limits_mib: None,
            recursive: false,
            preserve_original: true,
        }
    }

    #[test]
    fn groups_local_modification_dates_and_preserves_original() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("보고서.TXT");
        fs::write(&file, "hello").unwrap();
        let date = Local.with_ymd_and_hms(2024, 2, 29, 15, 0, 0).unwrap();
        File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_times(FileTimes::new().set_modified(date.into()))
            .unwrap();
        let dest = dir.path().join("result");
        let mut opts = options("date", &dest);
        let state = AppState::default();
        for (unit, expected) in [
            ("day", "2024-02-29"),
            ("month", "2024-02"),
            ("year", "2024"),
        ] {
            opts.date_unit = Some(unit.into());
            organize_files(
                vec![path_to_string(&file)],
                opts.clone(),
                false,
                Job::test(&state),
            )
            .unwrap();
            let output = dest.join(expected).join("보고서.TXT");
            assert_eq!(fs::read(output).unwrap(), b"hello");
            assert_eq!(fs::read(&file).unwrap(), b"hello");
        }
    }

    #[test]
    fn size_boundaries_are_inclusive_and_limits_validated() {
        let dir = tempfile::tempdir().unwrap();
        let mut opts = options("size", dir.path());
        let path = dir.path().join("a");
        let file = File::create(&path).unwrap();
        for (length, expected) in [
            (0, "01_0-1MiB"),
            (MIB - 1, "01_0-1MiB"),
            (MIB, "02_1-10MiB"),
            (10 * MIB, "03_10-100MiB"),
            (100 * MIB, "04_100MiB+"),
        ] {
            file.set_len(length).unwrap();
            assert_eq!(
                group_for(&path, &file.metadata().unwrap(), &opts).unwrap(),
                expected
            );
        }
        opts.size_limits_mib = Some(vec![1, 1, 2]);
        assert!(group_for(&path, &file.metadata().unwrap(), &opts).is_err());
    }

    #[test]
    fn preview_does_not_write_and_recursive_plan_excludes_outputs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let sub = root.join("child");
        fs::create_dir(&sub).unwrap();
        fs::write(root.join("name.txt"), "1").unwrap();
        fs::write(sub.join("name.txt"), "2").unwrap();
        let dest = root.join("out");
        let mut opts = options("extension", &dest);
        let state = AppState::default();
        let run = |o, preview| {
            organize_files(
                vec![path_to_string(root), path_to_string(&root.join("name.txt"))],
                o,
                preview,
                Job::test(&state),
            )
            .unwrap()
        };
        assert_eq!(run(opts.clone(), true).message, "1");
        assert!(!dest.exists());
        opts.recursive = true;
        opts.overwrite = true;
        assert_eq!(run(opts.clone(), false).output_paths.len(), 2);
        assert!(dest.join("txt/name (1).txt").is_file());
        assert_eq!(run(opts, true).message, "2");
    }

    #[test]
    fn moving_into_same_location_does_not_overwrite_the_input() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("txt");
        fs::create_dir(&target).unwrap();
        let input = target.join("note.txt");
        fs::write(&input, "safe").unwrap();
        let mut opts = options("extension", dir.path());
        opts.overwrite = true;
        let result = organize_files(
            vec![path_to_string(&input)],
            opts,
            false,
            Job::test(&AppState::default()),
        )
        .unwrap();
        assert_ne!(result.output_paths[0], path_to_string(&input));
        assert_eq!(fs::read(input).unwrap(), b"safe");
    }
}
