//! File type recognition by extension.

pub struct FileType {
    pub category: &'static str,
    pub mime: Option<&'static str>,
}

/// Lower-cased extension without the dot. Dotfiles such as `.gitignore` have none.
pub fn extension(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.len() <= 16 => ext.to_lowercase(),
        _ => String::new(),
    }
}

pub fn detect(name: &str, ext: &str) -> FileType {
    let (category, mime) = match ext {
        "pdf" => ("document", "application/pdf"),
        "txt" | "log" => ("document", "text/plain"),
        "md" | "markdown" | "mdx" => ("document", "text/markdown"),
        "rtf" => ("document", "application/rtf"),
        "docx" => ("document", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        "doc" => ("document", "application/msword"),
        "odt" => ("document", "application/vnd.oasis.opendocument.text"),
        "epub" => ("document", "application/epub+zip"),
        "xlsx" => ("spreadsheet", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        "xls" => ("spreadsheet", "application/vnd.ms-excel"),
        "csv" | "tsv" => ("spreadsheet", "text/csv"),
        "pptx" => ("presentation", "application/vnd.openxmlformats-officedocument.presentationml.presentation"),
        "ppt" => ("presentation", "application/vnd.ms-powerpoint"),
        "js" | "mjs" | "cjs" | "jsx" => ("code", "text/javascript"),
        "ts" | "tsx" | "mts" | "cts" => ("code", "text/typescript"),
        "html" | "htm" => ("code", "text/html"),
        "css" | "scss" | "less" => ("code", "text/css"),
        "py" => ("code", "text/x-python"),
        "rs" => ("code", "text/x-rust"),
        "go" => ("code", "text/x-go"),
        "sql" => ("code", "application/sql"),
        "sh" | "bash" | "zsh" | "ps1" | "bat" | "cmd" => ("code", "text/x-shellscript"),
        "c" | "h" | "cpp" | "hpp" | "cc" | "cs" | "java" | "kt" | "swift" | "rb" | "php" | "lua" | "vue" | "svelte"
        | "dart" | "r" => ("code", "text/plain"),
        "json" | "jsonl" => ("data", "application/json"),
        "yaml" | "yml" => ("data", "application/yaml"),
        "toml" => ("data", "application/toml"),
        "xml" => ("data", "application/xml"),
        "ini" | "conf" | "env" => ("data", "text/plain"),
        "db" | "sqlite" | "sqlite3" => ("data", "application/vnd.sqlite3"),
        "png" => ("image", "image/png"),
        "jpg" | "jpeg" => ("image", "image/jpeg"),
        "webp" => ("image", "image/webp"),
        "svg" => ("image", "image/svg+xml"),
        "gif" => ("image", "image/gif"),
        "bmp" => ("image", "image/bmp"),
        "ico" => ("image", "image/x-icon"),
        "avif" => ("image", "image/avif"),
        "heic" => ("image", "image/heic"),
        "tif" | "tiff" => ("image", "image/tiff"),
        "mp3" => ("audio", "audio/mpeg"),
        "wav" => ("audio", "audio/wav"),
        "flac" => ("audio", "audio/flac"),
        "ogg" => ("audio", "audio/ogg"),
        "m4a" => ("audio", "audio/mp4"),
        "mp4" => ("video", "video/mp4"),
        "mkv" => ("video", "video/x-matroska"),
        "mov" => ("video", "video/quicktime"),
        "webm" => ("video", "video/webm"),
        "avi" => ("video", "video/x-msvideo"),
        "zip" => ("archive", "application/zip"),
        "7z" => ("archive", "application/x-7z-compressed"),
        "rar" => ("archive", "application/vnd.rar"),
        "tar" => ("archive", "application/x-tar"),
        "gz" | "tgz" => ("archive", "application/gzip"),
        _ => {
            let category = match name.to_ascii_lowercase().as_str() {
                "dockerfile" | "makefile" => "code",
                "license" | "readme" | "notice" => "document",
                _ => "other",
            };
            return FileType { category, mime: (category != "other").then_some("text/plain") };
        }
    };
    FileType { category, mime: Some(mime) }
}

/// Whether Matter can read text or details from this format.
pub fn has_reader(ext: &str, path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let ft = detect(name, ext);
    match ft.category {
        "code" => true,
        "document" => !matches!(ext, "doc" | "odt" | "epub"),
        "spreadsheet" => ext != "xls",
        "presentation" => ext != "ppt",
        "data" => !matches!(ext, "db" | "sqlite" | "sqlite3"),
        "image" => true,
        "archive" => ext == "zip",
        _ => {
            matches!(ext, "bib" | "tex" | "gitignore" | "editorconfig" | "properties" | "gradle" | "diff" | "patch")
                || name.starts_with('.')
        }
    }
}

/// Files Windows would run rather than display. Opening one needs confirmation.
pub fn is_executable(ext: &str) -> bool {
    matches!(
        ext,
        "exe"
            | "com"
            | "bat"
            | "cmd"
            | "ps1"
            | "psm1"
            | "msi"
            | "msp"
            | "msix"
            | "appx"
            | "scr"
            | "pif"
            | "cpl"
            | "vbs"
            | "vbe"
            | "js"
            | "jse"
            | "wsf"
            | "wsh"
            | "hta"
            | "jar"
            | "reg"
            | "lnk"
            | "url"
            | "sh"
            | "py"
            | "pyw"
            | "msc"
            | "application"
            | "scf"
            | "settingcontent-ms"
            | "chm"
            | "dll"
            | "inf"
            | "iso"
            | "img"
            | "vhd"
            | "vhdx"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions() {
        assert_eq!(extension("Report.PDF"), "pdf");
        assert_eq!(extension(".gitignore"), "");
        assert_eq!(extension("a.tar.gz"), "gz");
        assert_eq!(extension("noext"), "");
    }

    #[test]
    fn categories() {
        assert_eq!(detect("a.rs", "rs").category, "code");
        assert_eq!(detect("Dockerfile", "").category, "code");
        assert_eq!(detect("x.unknown", "unknown").category, "other");
        assert!(is_executable("lnk") && !is_executable("pdf"));
    }
}
