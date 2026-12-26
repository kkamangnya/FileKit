use csv::{ByteRecord, ReaderBuilder};
use serde::Serialize;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use crate::services::job::Job;
use crate::types::CommandResult;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
    types: Vec<&'static str>,
    truncated: bool,
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn decode(bytes: &[u8], encoding: &str) -> CommandResult<String> {
    if encoding == "cp949" {
        return encoding_rs::EUC_KR
            .decode_without_bom_handling_and_without_replacement(bytes)
            .map(|value| value.into_owned())
            .ok_or_else(|| "Invalid CP949 text".into());
    }
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|_| "Invalid UTF-8. Try CP949.".into())
}

fn delimiter(path: &Path) -> u8 {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("tsv"))
    {
        b'\t'
    } else {
        b','
    }
}

pub fn preview(path: &Path, encoding: &str) -> CommandResult<Preview> {
    const LIMIT: u64 = 4 * 1024 * 1024;
    let file = File::open(path).map_err(error)?;
    let bytes = file.metadata().map_err(error)?.len();
    let mut reader = ReaderBuilder::new()
        .delimiter(delimiter(path))
        .flexible(true)
        .has_headers(false)
        .from_reader(file.take(LIMIT));
    let mut truncated = false;
    let mut next = |record: &ByteRecord| -> CommandResult<Vec<String>> {
        truncated |= record.len() > 64;
        record
            .iter()
            .take(64)
            .map(|value| {
                let text = decode(value, encoding)?;
                if text.chars().nth(160).is_some() {
                    truncated = true;
                    Ok(format!("{}…", text.chars().take(160).collect::<String>()))
                } else {
                    Ok(text)
                }
            })
            .collect()
    };
    let mut record = ByteRecord::new();
    if !reader.read_byte_record(&mut record).map_err(error)? {
        return Err("Empty CSV".into());
    }
    if bytes > LIMIT && reader.position().byte() >= LIMIT {
        return Err("CSV header exceeds 4 MiB".into());
    }
    let mut headers = next(&record)?;
    let mut rows = Vec::new();
    while reader.read_byte_record(&mut record).map_err(error)? {
        if rows.len() >= 200 || (bytes > LIMIT && reader.position().byte() >= LIMIT) {
            truncated = true;
            break;
        }
        let row = next(&record)?;
        headers.resize(headers.len().max(row.len()), String::new());
        rows.push(row);
    }
    let types = (0..headers.len())
        .map(|i| {
            let mut kind = "—";
            for value in rows
                .iter()
                .filter_map(|row| row.get(i))
                .filter(|value| !value.trim().is_empty())
            {
                let next = if value.parse::<f64>().is_ok_and(f64::is_finite) {
                    "123"
                } else if value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("false")
                {
                    "T/F"
                } else {
                    "Aa"
                };
                if kind != "—" && kind != next {
                    return "Aa";
                }
                kind = next;
            }
            kind
        })
        .collect();
    Ok(Preview {
        headers,
        rows,
        types,
        truncated: truncated || (bytes > LIMIT && reader.position().byte() >= LIMIT),
    })
}

pub fn to_json(path: &Path, out: &mut File, encoding: &str, job: Job<'_>) -> CommandResult<()> {
    let mut csv = ReaderBuilder::new()
        .delimiter(delimiter(path))
        .from_path(path)
        .map_err(error)?;
    let headers = csv
        .byte_headers()
        .map_err(error)?
        .iter()
        .map(|cell| decode(cell, encoding))
        .collect::<Result<Vec<_>, _>>()?;
    let mut seen = std::collections::HashSet::new();
    if headers.is_empty()
        || headers
            .iter()
            .any(|key| key.trim().is_empty() || !seen.insert(key))
    {
        return Err("CSV headers must be unique and non-empty".into());
    }
    let mut writer = std::io::BufWriter::new(out);
    writer.write_all(b"[").map_err(error)?;
    for (i, row) in csv.byte_records().enumerate() {
        job.check()?;
        let row = row.map_err(error)?;
        let mut object = serde_json::Map::new();
        for (key, cell) in headers.iter().zip(row.iter()) {
            object.insert(key.clone(), decode(cell, encoding)?.into());
        }
        if i > 0 {
            writer.write_all(b",").map_err(error)?;
        }
        writer.write_all(b"\n  ").map_err(error)?;
        serde_json::to_writer(&mut writer, &object).map_err(error)?;
    }
    writer.write_all(b"\n]\n").map_err(error)?;
    writer.flush().map_err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    #[test]
    fn handles_quoted_multiline_korean_and_preserves_leading_zeros() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sample.csv");
        let (data, _, _) = encoding_rs::EUC_KR.encode("이름,코드\r\n\"김,\n민\",001\r\n");
        std::fs::write(&path, data).unwrap();
        let result = preview(&path, "cp949").unwrap();
        assert_eq!(result.rows[0][0], "김,\n민");
        assert_eq!(result.types, ["Aa", "123"]);
        let dest = tmp.path().join("out.json");
        to_json(
            &path,
            &mut File::create(&dest).unwrap(),
            "cp949",
            Job::test(&AppState::default()),
        )
        .unwrap();
        let doc: serde_json::Value = serde_json::from_slice(&std::fs::read(dest).unwrap()).unwrap();
        assert_eq!(doc[0]["코드"], "001");
    }
    #[test]
    fn bounds_the_preview() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("data.tsv");
        std::fs::write(&path, format!("col1\tcol2\n{}", "1\ttrue\n".repeat(1000))).unwrap();
        let result = preview(&path, "utf8").unwrap();
        assert!(result.truncated);
        assert_eq!(result.rows.len(), 200);
        assert_eq!(result.types, ["123", "T/F"]);
    }
}
