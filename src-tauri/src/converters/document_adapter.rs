use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

use crate::services::job::Job;
use crate::types::CommandResult;

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn office_executable() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|dir| PathBuf::from(dir).join("LibreOffice/program/soffice.com"))
        .find(|path| path.is_file())
}

pub fn to_pdf(path: &Path, output: &mut File, job: Job<'_>) -> CommandResult<()> {
    let exe = office_executable().ok_or("LibreOffice is not installed")?;
    let work = tempfile::tempdir().map_err(error)?;
    let profile = tauri::Url::from_directory_path(work.path().join("profile"))
        .map_err(|_| "Invalid LibreOffice working directory")?;
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .arg(format!("-env:UserInstallation={profile}"))
        .args([
            "--headless",
            "--norestore",
            "--convert-to",
            "pdf",
            "--outdir",
        ])
        .arg(work.path())
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(error)?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(error)? {
            if !status.success() {
                return Err(format!("LibreOffice failed: {status}"));
            }
            break;
        }
        if job.check().is_err() || start.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            job.check()?;
            return Err("LibreOffice timed out".into());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    let file = work
        .path()
        .join(path.file_name().ok_or("Invalid input")?)
        .with_extension("pdf");
    let doc = lopdf::Document::load(&file).map_err(error)?;
    if doc.page_iter().next().is_none() {
        return Err("No PDF pages produced".into());
    }
    std::io::copy(&mut File::open(file).map_err(error)?, output).map_err(error)?;
    job.check()
}

fn read_xml(archive: &mut ZipArchive<File>, name: &str) -> CommandResult<String> {
    const LIMIT: u64 = 32 * 1024 * 1024;
    let mut xml = String::new();
    archive
        .by_name(name)
        .map_err(error)?
        .take(LIMIT + 1)
        .read_to_string(&mut xml)
        .map_err(error)?;
    if xml.len() > LIMIT as usize {
        return Err("Office XML part exceeds 32 MiB".into());
    }
    Ok(xml)
}

// Extract visible text runs, not XML metadata, style definitions or executable macros.
fn read_text(
    xml: &str,
    shared: &[String],
    strings: bool,
    job: Job<'_>,
) -> CommandResult<Vec<String>> {
    let mut reader = Reader::from_str(xml);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut cell = String::new();
    let mut reference = false;
    let mut text = false;
    loop {
        match reader.read_event().map_err(error)? {
            Event::Start(e) => match e.local_name().as_ref() {
                b"c" => {
                    reference = e
                        .try_get_attribute("t")
                        .map_err(error)?
                        .is_some_and(|attr| attr.value.as_ref() == b"s");
                    cell.clear();
                }
                b"t" | b"v" => {
                    text = true;
                }
                _ => {}
            },
            Event::Empty(e) if e.local_name().as_ref() == b"tab" => line.push('\t'),
            Event::Empty(e) if e.local_name().as_ref() == b"br" => line.push('\n'),
            Event::Text(e) if text => cell.push_str(&e.xml_content().map_err(error)?),
            Event::CData(e) if text => cell.push_str(&e.decode().map_err(error)?),
            Event::GeneralRef(e) if text => {
                let name = e.decode().map_err(error)?;
                if let Some(ch) = e.resolve_char_ref().map_err(error)? {
                    cell.push(ch);
                } else if let Some(value) = quick_xml::escape::resolve_predefined_entity(&name) {
                    cell.push_str(value);
                }
            }
            Event::End(e) => match e.local_name().as_ref() {
                b"t" | b"v" => {
                    text = false;
                    if !reference {
                        line.push_str(&cell);
                        cell.clear();
                    }
                }
                b"c" => {
                    if reference {
                        let index = cell.parse::<usize>().map_err(error)?;
                        line.push_str(shared.get(index).ok_or("Invalid shared string reference")?);
                    }
                    reference = false;
                    line.push('\t');
                }
                b"p" | b"row" | b"si" => {
                    job.check()?;
                    if strings || !line.is_empty() {
                        lines.push(line.trim_end_matches('\t').to_owned());
                    }
                    line.clear();
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    Ok(lines)
}

pub fn extract_text(path: &Path, ext: &str, out: &mut File, job: Job<'_>) -> CommandResult<()> {
    let mut archive = ZipArchive::new(File::open(path).map_err(error)?).map_err(error)?;
    let mut shared = vec![];
    let parts = if ext == "docx" {
        vec!["word/document.xml".to_owned()]
    } else {
        let prefix = if ext == "pptx" {
            "ppt/slides/slide"
        } else {
            "xl/worksheets/sheet"
        };
        if ext == "xlsx"
            && archive
                .file_names()
                .any(|name| name == "xl/sharedStrings.xml")
        {
            shared = read_text(
                &read_xml(&mut archive, "xl/sharedStrings.xml")?,
                &[],
                true,
                job,
            )?;
        }
        let mut parts: Vec<_> = archive
            .file_names()
            .filter_map(|name| {
                let index = name
                    .strip_prefix(prefix)?
                    .strip_suffix(".xml")?
                    .parse::<usize>()
                    .ok()?;
                Some((index, name.to_owned()))
            })
            .collect();
        parts.sort_unstable();
        parts.into_iter().map(|(_, name)| name).collect()
    };
    let mut found = false;
    for part in parts {
        job.check()?;
        for line in read_text(&read_xml(&mut archive, &part)?, &shared, false, job)? {
            found |= !line.trim().is_empty();
            writeln!(out, "{line}").map_err(error)?;
        }
        writeln!(out).map_err(error)?;
    }
    if !found {
        return Err("No extractable text found".into());
    }
    Ok(())
}
