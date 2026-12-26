use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use walkdir::WalkDir;

use crate::hash::service::sha256_file;
use crate::services::filesystem::path_to_string;
use crate::types::{CommandResult, DuplicateGroup, DuplicateReport};

struct Candidate {
    path: PathBuf,
    modified: Option<SystemTime>,
}

pub fn scan(
    paths: &[String],
    mut check: impl FnMut() -> CommandResult<()>,
    mut progress: impl FnMut(u8),
) -> CommandResult<DuplicateReport> {
    if paths.is_empty() {
        return Err("No input paths were provided".into());
    }

    let mut report = DuplicateReport::default();
    let mut seen = HashSet::new();
    let mut by_size: HashMap<u64, Vec<Candidate>> = HashMap::new();
    progress(0);
    for root in paths {
        check()?;
        // Resolve only selected roots. A file selected both by itself and via a
        // parent folder must not count as a second copy.
        let Ok(base) = fs::canonicalize(root) else {
            report.skipped += 1;
            continue;
        };
        let mut entries = WalkDir::new(root).follow_root_links(false).into_iter();
        while let Some(entry) = entries.next() {
            check()?;
            let Ok(entry) = entry else {
                report.skipped += 1;
                continue;
            };
            // Never let a skipped root link hide its explicitly selected target.
            if !entry.file_type().is_dir() && !entry.file_type().is_file() {
                report.skipped += 1;
                continue;
            }
            let path = entry.path();
            let key = match path.strip_prefix(root) {
                Ok(relative) if !relative.as_os_str().is_empty() => base.join(relative),
                _ => base.clone(),
            };
            if !seen.insert(key) {
                if entry.file_type().is_dir() {
                    entries.skip_current_dir();
                }
                continue;
            }
            if entry.file_type().is_dir() {
                continue;
            }
            let Ok(info) = entry.metadata() else {
                report.skipped += 1;
                continue;
            };
            report.scanned += 1;
            by_size.entry(info.len()).or_default().push(Candidate {
                path: entry.into_path(),
                modified: info.modified().ok(),
            });
        }
    }
    drop(seen);

    // Singleton sizes need no file reads. Weight progress by bytes, giving
    // zero-byte files one unit so all-empty selections also make progress.
    by_size.retain(|_, files| files.len() > 1);
    let total: u128 = by_size
        .iter()
        .map(|(&size, files)| u128::from(size.max(1)) * files.len() as u128)
        .sum();
    let mut done = 0;
    let mut last_percent = 0;
    let mut report_progress = |processed: u128| {
        let percent = (processed * 99 / total.max(1)).min(99) as u8;
        if percent > last_percent {
            progress(percent);
            last_percent = percent;
        }
    };
    for (size, files) in by_size {
        let mut by_hash: HashMap<String, Vec<String>> = HashMap::new();
        for file in files {
            check()?;
            let mut bytes = 0_u128;
            let result = sha256_file(&file.path, |read| {
                check()?;
                bytes += read as u128;
                if bytes > u128::from(size) {
                    return Err("File size changed during scan".into());
                }
                report_progress(done + bytes);
                Ok(())
            });
            check()?;
            done += u128::from(size.max(1));
            report_progress(done);
            // A changed or unreadable file is not reliable evidence of a match.
            match result {
                Ok(hash)
                    if bytes == size as u128
                        && fs::symlink_metadata(&file.path).is_ok_and(|info| {
                            info.is_file()
                                && info.len() == size
                                && info.modified().ok() == file.modified
                        }) =>
                {
                    report.hashed += 1;
                    by_hash
                        .entry(hash)
                        .or_default()
                        .push(path_to_string(&file.path));
                }
                _ => {
                    report.scanned -= 1;
                    report.skipped += 1;
                }
            }
        }
        for mut paths in by_hash.into_values().filter(|paths| paths.len() > 1) {
            paths.sort_unstable();
            report.groups.push(DuplicateGroup { size, paths });
        }
    }

    report.groups.sort_unstable_by(|a, b| {
        b.size
            .cmp(&a.size)
            .then_with(|| a.paths[0].cmp(&b.paths[0]))
    });
    check()?;
    progress(100);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static ID: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "filekit-scan-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn path(&self, name: &str) -> String {
            path_to_string(&self.0.join(name))
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn scans_nested_folders_without_reading_unique_sizes_or_counting_paths_twice() {
        let dir = Fixture::new();
        fs::create_dir(dir.path("하위")).unwrap();
        for (name, content) in [
            ("a", "same"),
            ("하위/b.txt", "same"),
            ("c", "diff"),
            ("only", "unique"),
            ("empty", ""),
            ("하위/empty", ""),
        ] {
            fs::write(dir.path(name), content).unwrap();
        }
        let paths = [
            dir.path("a"),
            dir.path(""),
            dir.path("하위"),
            dir.path("missing"),
        ];
        let mut events = Vec::new();
        let report = scan(&paths, || Ok(()), |p| events.push(p)).unwrap();
        assert_eq!((report.scanned, report.hashed, report.skipped), (6, 5, 1));
        assert_eq!(report.groups.len(), 2);
        assert_eq!(report.groups[0].size, 4);
        assert_eq!(
            report.groups[0].paths,
            [
                dir.path("a"),
                dir.path("하위/b.txt")
                    .replace('/', std::path::MAIN_SEPARATOR_STR)
            ]
        );
        assert_eq!(report.groups[1].size, 0);
        assert_eq!(report.groups[1].paths.len(), 2);
        assert_eq!(events.first(), Some(&0));
        assert_eq!(events.last(), Some(&100));
        assert!(events.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(fs::read(dir.path("a")).unwrap(), b"same");
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 5);
    }

    #[test]
    fn skips_unavailable_inputs_and_does_not_report_singletons() {
        let dir = Fixture::new();
        let path = dir.path("single");
        fs::write(&path, "one").unwrap();
        let report = scan(&[path.clone(), path, dir.path("gone")], || Ok(()), |_| {}).unwrap();
        assert!(report.groups.is_empty());
        assert_eq!((report.scanned, report.hashed, report.skipped), (1, 0, 1));
        assert!(scan(&[], || Ok(()), |_| {}).is_err());
    }

    #[test]
    fn reports_progress_for_empty_files() {
        let dir = Fixture::new();
        for name in ["a", "b", "c"] {
            fs::write(dir.path(name), []).unwrap();
        }
        let mut updates = Vec::new();
        let report = scan(&[dir.path("")], || Ok(()), |p| updates.push(p)).unwrap();
        assert_eq!(report.groups.len(), 1);
        assert_eq!(report.groups[0].paths.len(), 3);
        assert_eq!(updates, [0, 33, 66, 99, 100]);
    }

    #[test]
    fn cancellation_interrupts_a_multi_chunk_file() {
        let dir = Fixture::new();
        let paths = [dir.path("a"), dir.path("b")];
        for path in &paths {
            fs::write(path, vec![0; 512 * 1024]).unwrap();
        }
        let progress = std::cell::Cell::new(0);
        let result = scan(
            &paths,
            || {
                if progress.get() > 0 {
                    Err("cancelled".into())
                } else {
                    Ok(())
                }
            },
            |p| progress.set(p),
        );
        assert_eq!(result.unwrap_err(), "cancelled");
        assert!(progress.get() < 50);
    }

    #[test]
    fn ignores_content_that_changes_after_enumeration() {
        let dir = Fixture::new();
        let paths = [dir.path("a"), dir.path("b")];
        for path in &paths {
            fs::write(path, "same").unwrap();
        }
        let mut changed = false;
        let report = scan(
            &paths,
            || Ok(()),
            |p| {
                if p > 0 && !changed {
                    fs::write(&paths[1], "changed").unwrap();
                    changed = true;
                }
            },
        )
        .unwrap();
        assert_eq!((report.scanned, report.skipped), (1, 1));
        assert!(report.groups.is_empty());
    }
}
