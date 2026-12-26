mod extract;
mod volumes;
mod write;

pub use extract::extract;
pub use write::compress;

use crate::services::job::Job;
use std::io::{self, Read};

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

struct CheckedReader<'a, R>(R, Job<'a>);

impl<R: Read> Read for CheckedReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.1.check().map_err(io::Error::other)?;
        self.0.read(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::filesystem::path_to_string;
    use crate::state::AppState;
    use crate::types::{CompressionOptions, ExtractOptions};
    use std::fs;

    #[test]
    fn archives_round_trip_including_empty_and_nested_files() {
        for format in ["zip", "7z", "tar", "gz"] {
            let root = tempfile::tempdir().unwrap();
            let input = root.path().join("자료");
            fs::create_dir_all(input.join("sub")).unwrap();
            fs::write(input.join("sub/test.txt"), "contents").unwrap();
            fs::write(input.join("empty"), []).unwrap();
            let options = CompressionOptions {
                format: format.into(),
                output_dir: Some(path_to_string(root.path())),
                output_name: None,
                password: None,
                split_size_mb: None,
                preserve_paths: true,
                overwrite: false,
            };
            let state = AppState::default();
            let job = Job::test(&state);
            let result = compress(vec![path_to_string(&input)], options, job).unwrap();
            let out = root.path().join("out");
            let options = ExtractOptions {
                output_dir: Some(path_to_string(&out)),
                password: None,
                overwrite: false,
            };
            let files = extract(result.output_paths[0].clone(), options, job).unwrap();
            assert_eq!(files.output_paths.len(), 2, "{format}");
            assert_eq!(
                fs::read(out.join("자료/sub/test.txt")).unwrap(),
                b"contents"
            );
            assert_eq!(fs::read(out.join("자료/empty")).unwrap().len(), 0);
        }
    }

    #[test]
    fn encrypted_split_zip_round_trip() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("sample.bin");
        let bytes: Vec<u8> = (0..1_300_000)
            .scan(123_u32, |x, _| {
                *x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                Some((*x >> 24) as u8)
            })
            .collect();
        fs::write(&file, &bytes).unwrap();
        let options = CompressionOptions {
            format: "zip".into(),
            output_dir: Some(path_to_string(root.path())),
            output_name: Some("sample.zip".into()),
            password: Some("테스트".into()),
            split_size_mb: Some(1),
            preserve_paths: true,
            overwrite: false,
        };
        let state = AppState::default();
        let job = Job::test(&state);
        let result = compress(vec![path_to_string(&file)], options, job).unwrap();
        assert_eq!(result.output_paths.len(), 2);
        assert!(result.output_paths[0].ends_with(".zip.001"));
        let out = root.path().join("out");
        let mut opts = ExtractOptions {
            output_dir: Some(path_to_string(&out)),
            password: None,
            overwrite: false,
        };
        assert!(extract(result.output_paths[0].clone(), opts.clone(), job).is_err());
        assert!(!out.join("sample.bin").exists());
        opts.password = Some("테스트".into());
        extract(result.output_paths[0].clone(), opts, job).unwrap();
        assert_eq!(fs::read(out.join("sample.bin")).unwrap(), bytes);
    }
}
