//! Text and metadata extraction.
//!
//! Parsers for complex formats can hang, exhaust memory or crash on damaged
//! files, so they run in a separate process that is limited and replaceable.

use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

pub const WORKER_ARG: &str = "--extract-worker";
/// Larger files keep their metadata and hash, but their text is not read.
pub const MAX_FILE: u64 = 64 << 20;
const MAX_TEXT: usize = 2 << 20;
/// Limit on what one compressed entry may expand to.
const MAX_ENTRY: u64 = 48 << 20;
const WORKER_MEMORY: usize = 768 << 20;
/// Marks protocol lines; parsing libraries sometimes print to stdout themselves.
const MARK: &str = "\u{1}matter ";

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Extracted {
    /// `None` when the format has no text Matter can read.
    pub text: Option<String>,
    pub truncated: bool,
    pub meta: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize)]
struct Request {
    path: PathBuf,
    ext: String,
}

type Out = Result<Extracted, String>;

fn msg(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn extract(path: &Path, ext: &str) -> Out {
    let mut out = match ext {
        "pdf" => pdf(path)?,
        "docx" => office(path, |n| n == "word/document.xml", &["w:p", "w:br", "w:tab"], "w:t")?,
        "pptx" => office(path, |n| n.starts_with("ppt/slides/slide"), &["a:p"], "a:t")?,
        "xlsx" => office(path, |n| n == "xl/sharedStrings.xml" || n == "xl/workbook.xml", &["si"], "t")?,
        "rtf" => Extracted { text: Some(rtf(&std::fs::read(path).map_err(msg)?)), ..Default::default() },
        "zip" => zip_listing(path)?,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" | "avif" | "heic" | "tif" | "tiff" => image(path)?,
        "html" | "htm" | "svg" | "xml" => {
            let raw = plain(path)?;
            Extracted { text: raw.text.map(|t| strip_markup(&t)), ..raw }
        }
        _ => plain(path)?,
    };
    if let Some(t) = &mut out.text {
        // NUL would end the text early in SQLite's own functions.
        *t = t.replace('\0', "");
        if t.len() > MAX_TEXT {
            let end = (0..=MAX_TEXT).rev().find(|i| t.is_char_boundary(*i)).unwrap_or(0);
            t.truncate(end);
            out.truncated = true;
        }
    }
    Ok(out)
}

fn plain(path: &Path) -> Out {
    let mut buf = Vec::new();
    File::open(path).map_err(msg)?.take(MAX_TEXT as u64 + 1).read_to_end(&mut buf).map_err(msg)?;
    let truncated = buf.len() > MAX_TEXT;
    let utf16 = buf.starts_with(&[0xff, 0xfe]) || buf.starts_with(&[0xfe, 0xff]);
    if !utf16 && buf[..buf.len().min(8192)].contains(&0) {
        return Ok(Extracted::default());
    }
    let text = if utf16 {
        encoding_rs::UTF_16LE.decode(&buf).0.into_owned()
    } else {
        // A cut in the middle of a character is not evidence of another encoding.
        match std::str::from_utf8(&buf) {
            Ok(s) => s.trim_start_matches('\u{feff}').to_string(),
            Err(e) if truncated && e.error_len().is_none() => {
                String::from_utf8_lossy(&buf[..e.valid_up_to()]).into_owned()
            }
            Err(_) => encoding_rs::WINDOWS_1252.decode(&buf).0.into_owned(),
        }
    };
    let meta = vec![("lines".to_string(), text.lines().count().to_string())];
    Ok(Extracted { text: Some(text), truncated, meta })
}

fn pdf(path: &Path) -> Out {
    let pages = pdf_extract::extract_text_by_pages(path).map_err(msg)?;
    Ok(Extracted {
        meta: vec![("pages".into(), pages.len().to_string())],
        text: Some(pages.join("\n")),
        truncated: false,
    })
}

fn image(path: &Path) -> Out {
    // Unknown dimensions are simply absent; the image itself is still indexed.
    let meta = match imagesize::size(path) {
        Ok(s) => vec![("dimensions".to_string(), format!("{} x {}", s.width, s.height))],
        Err(_) => vec![],
    };
    Ok(Extracted { meta, ..Default::default() })
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<BufReader<File>>, String> {
    zip::ZipArchive::new(BufReader::new(File::open(path).map_err(msg)?)).map_err(msg)
}

fn zip_listing(path: &Path) -> Out {
    let zip = open_zip(path)?;
    let mut names: Vec<&str> = zip.file_names().collect();
    names.sort_unstable();
    Ok(Extracted {
        meta: vec![("entries".into(), names.len().to_string())],
        text: Some(names.join("\n")),
        truncated: false,
    })
}

/// Reads the text runs of an Office Open XML package.
fn office(path: &Path, wanted: impl Fn(&str) -> bool, breaks: &[&str], run: &str) -> Out {
    let mut zip = open_zip(path)?;
    let mut parts: Vec<String> = zip.file_names().filter(|n| wanted(n)).map(String::from).collect();
    // slide2 before slide10.
    parts.sort_by_key(|n| (n.len(), n.clone()));
    let mut text = String::new();
    let mut meta = Vec::new();
    let slides = parts.iter().filter(|p| p.contains("/slide")).count();
    if slides > 0 {
        meta.push(("slides".to_string(), slides.to_string()));
    }
    for p in parts {
        let xml = entry(&mut zip, &p)?;
        read_xml(&xml, &mut text, breaks, run)?;
        text.push('\n');
        if text.len() > MAX_TEXT {
            break;
        }
    }
    if let Ok(core) = entry(&mut zip, "docProps/core.xml") {
        for (tag, key) in [("dc:title", "title"), ("dc:creator", "author")] {
            let mut v = String::new();
            read_xml(&core, &mut v, &[], tag)?;
            if !v.trim().is_empty() {
                meta.push((key.into(), v.trim().into()));
            }
        }
    }
    Ok(Extracted { text: Some(text), truncated: false, meta })
}

fn entry(zip: &mut zip::ZipArchive<BufReader<File>>, name: &str) -> Result<String, String> {
    let mut buf = Vec::new();
    zip.by_name(name).map_err(msg)?.take(MAX_ENTRY).read_to_end(&mut buf).map_err(msg)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn read_xml(xml: &str, out: &mut String, breaks: &[&str], run: &str) -> Result<(), String> {
    use quick_xml::events::Event;
    let mut r = quick_xml::Reader::from_str(xml);
    let mut inside = false;
    loop {
        match r.read_event().map_err(msg)? {
            Event::Eof => return Ok(()),
            Event::Start(e) if e.name().as_ref() == run.as_bytes() => inside = true,
            Event::Start(e) | Event::Empty(e) if e.name().as_ref() == b"sheet" => {
                if let Ok(Some(a)) = e.try_get_attribute("name") {
                    out.push_str(&String::from_utf8_lossy(&a.value));
                    out.push('\n');
                }
            }
            Event::End(e) if e.name().as_ref() == run.as_bytes() => inside = false,
            Event::Text(t) if inside => out.push_str(&t.decode().map_err(msg)?),
            Event::GeneralRef(e) if inside => {
                if let Ok(Some(c)) = e.resolve_char_ref() {
                    out.push(c);
                } else {
                    out.push_str(match e.as_ref() {
                        b"amp" => "&",
                        b"lt" => "<",
                        b"gt" => ">",
                        b"quot" => "\"",
                        b"apos" => "'",
                        _ => "",
                    });
                }
            }
            Event::End(e) if breaks.iter().any(|b| b.as_bytes() == e.name().as_ref()) => out.push('\n'),
            Event::Empty(e) if breaks.iter().any(|b| b.as_bytes() == e.name().as_ref()) => out.push('\n'),
            _ => {}
        }
        if out.len() > MAX_TEXT {
            return Ok(());
        }
    }
}

/// Removes tags, scripts and styles. Good enough for indexing, not for display.
fn strip_markup(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len() / 2);
    let mut i = 0;
    while let Some(open) = s[i..].find('<').map(|p| p + i) {
        out.push_str(&s[i..open]);
        out.push(' ');
        let skip = ["script", "style"].iter().find(|t| lower[open + 1..].starts_with(**t));
        let end = match skip {
            Some(t) => lower[open..].find(&format!("</{t}")).map(|p| p + open + 1),
            None => Some(open),
        };
        match end.and_then(|e| s[e..].find('>').map(|p| p + e + 1)) {
            Some(e) => i = e,
            None => return out,
        }
    }
    out.push_str(&s[i..]);
    for (a, b) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")] {
        out = out.replace(a, b);
    }
    out
}

/// Plain text of an RTF document: control words dropped, special groups skipped.
fn rtf(b: &[u8]) -> String {
    const HIDDEN: &[&str] =
        &["fonttbl", "colortbl", "stylesheet", "info", "pict", "object", "header", "footer", "themedata"];
    let mut out = String::new();
    let (mut depth, mut hidden_at, mut i, mut skip) = (0usize, None::<usize>, 0, 0);
    while i < b.len() {
        let c = b[i];
        i += 1;
        match c {
            b'{' => depth += 1,
            b'}' => {
                if hidden_at == Some(depth) {
                    hidden_at = None;
                }
                depth = depth.saturating_sub(1);
            }
            b'\\' if i < b.len() => {
                let n = b[i];
                if n == b'\'' {
                    let hex = b
                        .get(i + 1..i + 3)
                        .and_then(|h| std::str::from_utf8(h).ok())
                        .and_then(|h| u8::from_str_radix(h, 16).ok());
                    i += 3;
                    if skip > 0 {
                        skip -= 1;
                    } else if let (Some(v), None) = (hex, hidden_at) {
                        out.push_str(&encoding_rs::WINDOWS_1252.decode_without_bom_handling(&[v]).0);
                    }
                } else if n.is_ascii_alphabetic() {
                    let s = i;
                    while i < b.len() && b[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word = std::str::from_utf8(&b[s..i]).unwrap_or("");
                    let s = i;
                    if i < b.len() && b[i] == b'-' {
                        i += 1;
                    }
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                    let num: i32 = std::str::from_utf8(&b[s..i]).ok().and_then(|n| n.parse().ok()).unwrap_or(0);
                    if i < b.len() && b[i] == b' ' {
                        i += 1;
                    }
                    if HIDDEN.contains(&word) && hidden_at.is_none() {
                        hidden_at = Some(depth);
                    } else if hidden_at.is_none() {
                        match word {
                            "par" | "line" | "row" => out.push('\n'),
                            "tab" | "cell" => out.push('\t'),
                            "u" => {
                                out.push(char::from_u32(if num < 0 { num + 65536 } else { num } as u32).unwrap_or(' '));
                                skip = 1;
                            }
                            _ => {}
                        }
                    }
                } else {
                    i += 1;
                    if n == b'*' && hidden_at.is_none() {
                        hidden_at = Some(depth);
                    } else if hidden_at.is_none() && matches!(n, b'\\' | b'{' | b'}') {
                        out.push(n as char);
                    }
                }
            }
            b'\r' | b'\n' => {}
            _ if skip > 0 => skip -= 1,
            _ if hidden_at.is_none() => out.push(c as char),
            _ => {}
        }
    }
    out
}

// ---- worker process ----

/// Serves requests from stdin until it closes.
pub fn worker_main() {
    std::panic::set_hook(Box::new(|_| {}));
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { return };
        let out: Out = match serde_json::from_str::<Request>(&line) {
            Ok(r) => std::panic::catch_unwind(|| extract(&r.path, &r.ext))
                .unwrap_or_else(|_| Err("The file is damaged or uses an unsupported feature".into())),
            Err(e) => Err(msg(e)),
        };
        let json = serde_json::to_string(&out).unwrap_or_default();
        let mut o = std::io::stdout().lock();
        if writeln!(o, "\n{MARK}{json}").and_then(|()| o.flush()).is_err() {
            return;
        }
    }
}

struct Worker {
    child: Child,
    stdin: ChildStdin,
    replies: Receiver<String>,
    _limits: limits::Limits,
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Runs extractions in a worker process, replacing it whenever it misbehaves.
pub struct Extractor {
    program: PathBuf,
    pub timeout: Duration,
    worker: Option<Worker>,
}

impl Extractor {
    pub fn new(program: PathBuf) -> Self {
        Self { program, timeout: Duration::from_secs(25), worker: None }
    }

    fn start(&self) -> std::io::Result<Worker> {
        let mut cmd = Command::new(&self.program);
        cmd.arg(WORKER_ARG).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
            cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        }
        let mut child = cmd.spawn()?;
        let limits = limits::Limits::apply(&child, WORKER_MEMORY);
        let (tx, replies) = std::sync::mpsc::channel();
        let stdout = BufReader::new(child.stdout.take().expect("stdout is piped"));
        std::thread::spawn(move || {
            for line in stdout.split(b'\n').map_while(Result::ok) {
                if let Some(json) = String::from_utf8_lossy(&line).strip_prefix(MARK) {
                    if tx.send(json.trim_end().to_string()).is_err() {
                        return;
                    }
                }
            }
        });
        Ok(Worker { stdin: child.stdin.take().expect("stdin is piped"), child, replies, _limits: limits })
    }

    /// `stop` is polled so closing the application never waits for a slow file.
    pub fn run(&mut self, path: &Path, ext: &str, stop: impl Fn() -> bool) -> Out {
        if self.worker.is_none() {
            self.worker = Some(self.start().map_err(|e| format!("The extraction process could not start: {e}"))?);
        }
        let w = self.worker.as_mut().expect("just started");
        let req = serde_json::to_string(&Request { path: path.into(), ext: ext.into() }).map_err(msg)?;
        let sent = writeln!(w.stdin, "{req}").and_then(|()| w.stdin.flush());
        let end = Instant::now() + self.timeout;
        let failure = if sent.is_err() {
            "The extraction process ended unexpectedly"
        } else {
            loop {
                match w.replies.recv_timeout(Duration::from_millis(100)) {
                    Ok(json) => return serde_json::from_str::<Out>(&json).map_err(msg)?,
                    Err(RecvTimeoutError::Disconnected) => {
                        break "The file made the extraction process crash or run out of memory"
                    }
                    Err(RecvTimeoutError::Timeout) if stop() => break "Stopped",
                    Err(RecvTimeoutError::Timeout) if Instant::now() > end => break "Reading this file took too long",
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
        };
        self.worker = None;
        Err(failure.into())
    }
}

#[cfg(windows)]
mod limits {
    use std::{os::windows::io::AsRawHandle, process::Child};
    use windows_sys::Win32::{Foundation::*, System::JobObjects::*};

    /// A job object that caps memory and ends the worker if Matter itself dies.
    pub struct Limits(HANDLE);
    // SAFETY: a job handle may be used and closed from any thread.
    unsafe impl Send for Limits {}

    impl Limits {
        pub fn apply(child: &Child, memory: usize) -> Self {
            // SAFETY: plain Win32 calls on a fresh job handle, a live process handle and a correctly sized struct.
            // Failure leaves the worker unlimited, but the timeout still applies.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags =
                    JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                info.ProcessMemoryLimit = memory;
                SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    std::mem::size_of_val(&info) as u32,
                );
                AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE);
                Self(job)
            }
        }
    }
    impl Drop for Limits {
        fn drop(&mut self) {
            // SAFETY: the handle is owned and closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(not(windows))]
mod limits {
    pub struct Limits;
    impl Limits {
        pub fn apply(_: &std::process::Child, _: usize) -> Self {
            Self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, body: &[u8]) -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(name);
        std::fs::write(&p, body).unwrap();
        (d, p)
    }

    #[test]
    fn encodings() {
        let (_d, p) = file("a.txt", b"caf\xe9");
        assert_eq!(extract(&p, "txt").unwrap().text.unwrap(), "café");
        let (_d, p) = file("a.txt", &[0xff, 0xfe, b'h', 0, b'i', 0]);
        assert_eq!(extract(&p, "txt").unwrap().text.unwrap(), "hi");
        let (_d, p) = file("a.bin", b"ab\0cd");
        assert!(extract(&p, "bin").unwrap().text.is_none());
    }

    #[test]
    fn rtf_and_markup() {
        let t = rtf(br"{\rtf1{\fonttbl{\f0 Arial;}}Caf\'e9 \b bold\b0\par next \u8364? {\*\generator X}end}");
        assert_eq!(t, "Café bold\nnext € end");
        let h = strip_markup("<p>One &amp; two</p><script>if (a<b) x()</script><b>three</b>");
        assert_eq!(h.split_whitespace().collect::<Vec<_>>().join(" "), "One & two three");
    }

    #[test]
    fn docx_text_and_title() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.docx");
        let mut z = zip::ZipWriter::new(File::create(&p).unwrap());
        for (n, b) in [
            (
                "word/document.xml",
                "<w:document><w:p><w:r><w:t>Hello</w:t></w:r></w:p><w:p><w:t>R&amp;D</w:t></w:p></w:document>",
            ),
            ("docProps/core.xml", "<c><dc:title>Plan</dc:title></c>"),
        ] {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        let e = extract(&p, "docx").unwrap();
        assert_eq!(e.text.unwrap().trim(), "Hello\nR&D");
        assert_eq!(e.meta, [("title".to_string(), "Plan".to_string())]);
    }

    #[test]
    fn damaged_packages_are_errors() {
        let (_d, p) = file("a.docx", b"not a zip");
        assert!(extract(&p, "docx").is_err());
    }
}
