//! Loopback HTTP preview server for local artifacts (PDF, HTML, SVG, Office OOXML)
//! and sandboxed `visualize` code snippets.
//!
//! Keeps `browser::allowed()` strictly restricted to HTTP/HTTPS while giving WebView2
//! full native PDF/HTML/SVG rendering via unguessable single-session UUID tokens.
use crate::transport::hidden;
use anyhow::{Context, Result, bail};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    sync::{Arc, Mutex, OnceLock},
    thread,
};
use uuid::Uuid;

#[derive(Clone)]
struct Entry {
    content_type: &'static str,
    bytes: Arc<Vec<u8>>,
    csp: Option<&'static str>,
}

struct Server {
    port: u16,
    entries: Arc<Mutex<HashMap<String, Entry>>>,
}

static SERVER: OnceLock<Result<Server, String>> = OnceLock::new();

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "pdf" => "application/pdf",
        "html" | "htm" => "text/html; charset=utf-8",
        "svg" => "image/svg+xml; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "css" => "text/css; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "txt" | "md" | "tex" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn ensure_server() -> Result<&'static Server> {
    let res = SERVER.get_or_init(|| {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let entries: Arc<Mutex<HashMap<String, Entry>>> = Arc::new(Mutex::new(HashMap::new()));
        let store = entries.clone();
        thread::Builder::new()
            .name("rcodex-preview".into())
            .spawn(move || serve_loop(listener, store))
            .map_err(|e| e.to_string())?;
        Ok(Server { port, entries })
    });
    res.as_ref().map_err(|e| anyhow::anyhow!("{e}"))
}

fn serve_loop(listener: TcpListener, entries: Arc<Mutex<HashMap<String, Entry>>>) {
    for stream in listener.incoming().flatten() {
        let entries = entries.clone();
        let _ = thread::Builder::new().spawn(move || {
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                return;
            }
            let mut parts = line.split_whitespace();
            let method = parts.next().unwrap_or("");
            let target = parts.next().unwrap_or("");
            let token = target
                .split('?')
                .next()
                .unwrap_or("")
                .strip_prefix("/p/")
                .and_then(|rest| rest.split('/').next())
                .unwrap_or("");
            let found = if matches!(method, "GET" | "HEAD") && !token.is_empty() {
                entries.lock().ok().and_then(|m| m.get(token).cloned())
            } else {
                None
            };
            let mut out = stream;
            if let Some(entry) = found {
                let csp_hdr = entry
                    .csp
                    .map(|v| format!("Content-Security-Policy: {v}\r\n"))
                    .unwrap_or_default();
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n{csp_hdr}Connection: close\r\n\r\n",
                    entry.content_type,
                    entry.bytes.len()
                );
                let _ = out.write_all(header.as_bytes());
                if method == "GET" {
                    let _ = out.write_all(&entry.bytes);
                }
            } else {
                let body = b"Not found";
                let header = format!(
                    "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = out.write_all(header.as_bytes());
                let _ = out.write_all(body);
            }
            let _ = out.flush();
        });
    }
}

fn register_bytes(
    filename: &str,
    content_type: &'static str,
    bytes: Vec<u8>,
    csp: Option<&'static str>,
) -> Result<String> {
    let srv = ensure_server()?;
    let token = Uuid::new_v4().simple().to_string();
    let safe_name: String = filename
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let safe_name = if safe_name.is_empty() {
        "preview.html".to_owned()
    } else {
        safe_name
    };
    let mut map = srv
        .entries
        .lock()
        .map_err(|_| anyhow::anyhow!("Preview store poisoned"))?;
    if map.len() >= 64 {
        if let Some(old) = map.keys().next().cloned() {
            map.remove(&old);
        }
    }
    map.insert(
        token.clone(),
        Entry {
            content_type,
            bytes: Arc::new(bytes),
            csp,
        },
    );
    Ok(format!("http://127.0.0.1:{}/p/{token}/{safe_name}", srv.port))
}

/// Registers a local file (PDF, HTML, SVG, image) for loopback preview.
pub fn register_file(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("Cannot read {}", path.display()))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("preview");
    let ctype = content_type_for(path);
    register_bytes(name, ctype, bytes, None)
}

/// Wraps an HTML or SVG snippet from an assistant code block inside a sandboxed preview page.
pub fn wrap_visual_snippet(lang: &str, code: &str) -> String {
    let lower = lang.trim().to_ascii_lowercase();
    if lower == "svg" || code.trim_start().starts_with("<svg") {
        format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><style>body{{margin:0;padding:24px;background:#141416;color:#f3f3f4;display:flex;align-items:center;justify-content:center;min-height:100vh;box-sizing:border-box;font-family:system-ui,sans-serif}}svg{{max-width:100%;height:auto;background:#fff;border-radius:10px;padding:12px;box-shadow:0 8px 32px rgba(0,0,0,.35)}}</style></head><body>{code}</body></html>"
        )
    } else if code.to_ascii_lowercase().contains("<html")
        || code.to_ascii_lowercase().contains("<!doctype")
    {
        code.to_owned()
    } else {
        format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><style>body{{margin:0;padding:20px;font-family:system-ui,-apple-system,Segoe UI,sans-serif;background:#ffffff;color:#18181b;line-height:1.5}}</style></head><body>{code}</body></html>"
        )
    }
}

/// Registers an interactive `visualize` HTML/SVG snippet with a strict CSP sandbox header.
pub fn register_visual_snippet(lang: &str, code: &str) -> Result<String> {
    let html = wrap_visual_snippet(lang, code);
    let csp = "default-src 'none'; img-src data: blob:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; font-src data:; connect-src 'none'; frame-ancestors 'none';";
    register_bytes(
        "visualize.html",
        "text/html; charset=utf-8",
        html.into_bytes(),
        Some(csp),
    )
}

/// Converts a local `.docx`, `.xlsx`, or `.pptx` archive to readable HTML using
/// Windows PowerShell (`System.IO.Compression.FileSystem`), avoiding new Rust dependencies.
pub fn convert_office_to_html(path: &Path) -> Result<String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "docx" | "xlsx" | "pptx") {
        bail!("Unsupported Office format: .{ext}");
    }
    let script = r#"
$ErrorActionPreference = 'Stop'
$FilePath = $env:RCODEX_OFFICE_FILE
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$zip = [System.IO.Compression.ZipFile]::OpenRead($FilePath)
try {
    function Read-Entry([string]$name) {
        $norm = $name.Replace('\','/')
        $e = $zip.Entries | Where-Object { $_.FullName.Replace('\','/') -eq $norm } | Select-Object -First 1
        if ($null -eq $e) { return $null }
        $sr = New-Object System.IO.StreamReader($e.Open(), [System.Text.Encoding]::UTF8)
        try { return $sr.ReadToEnd() } finally { $sr.Dispose() }
    }
    function Esc([string]$s) {
        if ($null -eq $s) { return '' }
        return [System.Net.WebUtility]::HtmlEncode($s)
    }
    $ext = [System.IO.Path]::GetExtension($FilePath).ToLowerInvariant()
    $title = Esc([System.IO.Path]::GetFileName($FilePath))
    $sb = New-Object System.Text.StringBuilder
    [void]$sb.Append("<!doctype html><html><head><meta charset='utf-8'><title>$title</title>")
    [void]$sb.Append("<style>body{font-family:Segoe UI,system-ui,sans-serif;max-width:960px;margin:0 auto;padding:28px;background:#fafafb;color:#18181b;line-height:1.55}h1{font-size:20px;margin:0 0 18px;border-bottom:1px solid #e4e4e7;padding-bottom:8px}h2{font-size:15px;margin:22px 0 8px;color:#3f3f46}p{margin:0 0 8px;white-space:pre-wrap}table{border-collapse:collapse;width:100%;margin:10px 0 18px;background:#fff}td,th{border:1px solid #e4e4e7;padding:6px 8px;text-align:left;font-size:12.5px}section{background:#fff;border:1px solid #e4e4e7;border-radius:10px;padding:16px;margin:12px 0}</style></head><body><h1>$title</h1>")
    if ($ext -eq '.docx') {
        $xmlText = Read-Entry 'word/document.xml'
        if ($null -eq $xmlText) { throw 'word/document.xml not found' }
        [xml]$doc = $xmlText
        $ns = New-Object System.Xml.XmlNamespaceManager($doc.NameTable)
        $ns.AddNamespace('w','http://schemas.openxmlformats.org/wordprocessingml/2006/main')
        foreach ($p in $doc.SelectNodes('//w:body/w:p', $ns)) {
            $t = ($p.SelectNodes('.//w:t', $ns) | ForEach-Object { $_.InnerText }) -join ''
            if ($t.Trim().Length -gt 0) { [void]$sb.Append("<p>$(Esc $t)</p>") }
        }
        foreach ($tbl in $doc.SelectNodes('//w:body/w:tbl', $ns)) {
            [void]$sb.Append('<table>')
            foreach ($tr in $tbl.SelectNodes('./w:tr', $ns)) {
                [void]$sb.Append('<tr>')
                foreach ($tc in $tr.SelectNodes('./w:tc', $ns)) {
                    $t = ($tc.SelectNodes('.//w:t', $ns) | ForEach-Object { $_.InnerText }) -join ' '
                    [void]$sb.Append("<td>$(Esc $t)</td>")
                }
                [void]$sb.Append('</tr>')
            }
            [void]$sb.Append('</table>')
        }
    } elseif ($ext -eq '.xlsx') {
        $shared = @()
        $ssText = Read-Entry 'xl/sharedStrings.xml'
        if ($null -ne $ssText) {
            [xml]$ss = $ssText
            $nsS = New-Object System.Xml.XmlNamespaceManager($ss.NameTable)
            $nsS.AddNamespace('x','http://schemas.openxmlformats.org/spreadsheetml/2006/main')
            foreach ($si in $ss.SelectNodes('//x:si', $nsS)) {
                $shared += (($si.SelectNodes('.//x:t', $nsS) | ForEach-Object { $_.InnerText }) -join '')
            }
        }
        $sheets = $zip.Entries | Where-Object { $_.FullName.Replace('\','/') -match '^xl/worksheets/sheet\d+\.xml$' } | Sort-Object { $_.FullName.Replace('\','/') } | Select-Object -First 8
        foreach ($sh in $sheets) {
            [void]$sb.Append("<h2>$(Esc $sh.Name)</h2><table>")
            [xml]$sx = (Read-Entry $sh.FullName)
            $nsX = New-Object System.Xml.XmlNamespaceManager($sx.NameTable)
            $nsX.AddNamespace('x','http://schemas.openxmlformats.org/spreadsheetml/2006/main')
            $rows = $sx.SelectNodes('//x:sheetData/x:row', $nsX) | Select-Object -First 200
            foreach ($r in $rows) {
                [void]$sb.Append('<tr>')
                foreach ($cell in $r.SelectNodes('./x:c', $nsX)) {
                    $val = ''
                    $vNode = $cell.SelectSingleNode('./x:v', $nsX)
                    if ($null -ne $vNode) {
                        if ($cell.GetAttribute('t') -eq 's') {
                            $idx = [int]$vNode.InnerText
                            if ($idx -ge 0 -and $idx -lt $shared.Count) { $val = $shared[$idx] }
                        } else { $val = $vNode.InnerText }
                    }
                    [void]$sb.Append("<td>$(Esc $val)</td>")
                }
                [void]$sb.Append('</tr>')
            }
            [void]$sb.Append('</table>')
        }
    } else {
        $slides = $zip.Entries | Where-Object { $_.FullName.Replace('\','/') -match '^ppt/slides/slide\d+\.xml$' } | Sort-Object { [int]([regex]::Match($_.Name,'\d+').Value) } | Select-Object -First 40
        foreach ($sl in $slides) {
            $num = [regex]::Match($sl.Name,'\d+').Value
            [void]$sb.Append("<section><h2>Slide $num</h2>")
            [xml]$sx = (Read-Entry $sl.FullName)
            $nsP = New-Object System.Xml.XmlNamespaceManager($sx.NameTable)
            $nsP.AddNamespace('a','http://schemas.openxmlformats.org/drawingml/2006/main')
            foreach ($p in $sx.SelectNodes('//a:p', $nsP)) {
                $t = ($p.SelectNodes('.//a:t', $nsP) | ForEach-Object { $_.InnerText }) -join ''
                if ($t.Trim().Length -gt 0) { [void]$sb.Append("<p>$(Esc $t)</p>") }
            }
            [void]$sb.Append('</section>')
        }
    }
    [void]$sb.Append('</body></html>')
    [Console]::Out.Write($sb.ToString())
} finally {
    $zip.Dispose()
}
"#;
    let out = hidden("powershell.exe")
        .env("RCODEX_OFFICE_FILE", path)
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script])
        .output()
        .context("Failed to launch PowerShell for Office preview")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("Office preview failed: {}", err.trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Registers an Office document (`.docx`/`.xlsx`/`.pptx`) converted to HTML on loopback.
pub fn register_office_preview(path: &Path) -> Result<String> {
    let html = convert_office_to_html(path)?;
    let csp = "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none';";
    register_bytes(
        "office-preview.html",
        "text/html; charset=utf-8",
        html.into_bytes(),
        Some(csp),
    )
}

/// Starter templates for the Artifact Template Picker in New File dialog.
pub fn artifact_template(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "html" => (
            "index.html",
            "<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\">\n  <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n  <title>Artifact</title>\n  <style>body{font-family:system-ui,sans-serif;max-width:860px;margin:40px auto;padding:0 20px;line-height:1.5}</style>\n</head>\n<body>\n  <h1>Hello</h1>\n  <p>Interactive artifact template.</p>\n</body>\n</html>\n",
        ),
        "tex" => (
            "document.tex",
            "\\documentclass{article}\n\\usepackage[utf8]{inputenc}\n\\title{Document}\n\\author{}\n\\date{\\today}\n\\begin{document}\n\\maketitle\n\\section{Introduction}\nHello from RCodex.\n\\end{document}\n",
        ),
        "svg" => (
            "diagram.svg",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 400 200\" width=\"400\" height=\"200\">\n  <rect x=\"10\" y=\"10\" width=\"380\" height=\"180\" rx=\"16\" fill=\"#f4f4f5\" stroke=\"#d4d4d8\"/>\n  <text x=\"200\" y=\"106\" text-anchor=\"middle\" font-family=\"system-ui\" font-size=\"18\" fill=\"#18181b\">RCodex SVG</text>\n</svg>\n",
        ),
        _ => (
            "notes.md",
            "# Title\n\n## Summary\n\n- Item 1\n- Item 2\n",
        ),
    }
}

/// Creates a minimal valid `.docx` or `.xlsx` starter archive via PowerShell if requested.
pub fn write_office_template(target: &Path, kind: &str) -> Result<()> {
    let entries: &[(&str, &str)] = match kind {
        "docx" => &[
            (
                "[Content_Types].xml",
                r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
            ),
            (
                "word/document.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>New Document</w:t></w:r></w:p><w:sectPr/></w:body></w:document>"#,
            ),
        ],
        "xlsx" => &[
            (
                "[Content_Types].xml",
                r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
            ),
            (
                "xl/workbook.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Item</t></is></c><c r="B1" t="inlineStr"><is><t>Value</t></is></c></row></sheetData></worksheet>"#,
            ),
        ],
        _ => bail!("Unsupported Office template kind: {kind}"),
    };
    let tmp_dir = std::env::temp_dir().join(format!("rcodex-tpl-{}", Uuid::new_v4().simple()));
    let _ = fs::remove_dir_all(&tmp_dir);
    for (rel, body) in entries {
        let dest = tmp_dir.join(rel);
        if let Some(p) = dest.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(&dest, body)?;
    }
    let script = r#"
$ErrorActionPreference='Stop'
$Src = $env:RCODEX_OFFICE_SRC
$Dst = $env:RCODEX_OFFICE_DST
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
if (Test-Path $Dst) { Remove-Item $Dst -Force }
$zip = [System.IO.Compression.ZipFile]::Open($Dst, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    $rootLen = [System.IO.Path]::GetFullPath($Src).TrimEnd('\').Length + 1
    Get-ChildItem -Path $Src -Recurse -File | ForEach-Object {
        $rel = [System.IO.Path]::GetFullPath($_.FullName).Substring($rootLen).Replace('\','/')
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, $rel)
    }
} finally {
    $zip.Dispose()
}
"#;
    let out = hidden("powershell.exe")
        .env("RCODEX_OFFICE_SRC", &tmp_dir)
        .env("RCODEX_OFFICE_DST", target)
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script])
        .output();
    let _ = fs::remove_dir_all(&tmp_dir);
    let out = out.context("Failed to launch PowerShell to write Office template")?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpStream;

    #[test]
    fn loopback_server_serves_registered_token_and_rejects_bad_token() {
        let url = register_visual_snippet("svg", "<svg><circle r='5'/></svg>").unwrap();
        assert!(url.starts_with("http://127.0.0.1:"));
        let parsed = url::Url::parse(&url).unwrap();
        let port = parsed.port().unwrap();
        let path = parsed.path();

        let mut ok_stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(ok_stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut resp = String::new();
        ok_stream.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"));
        assert!(resp.contains("Content-Security-Policy:"));
        assert!(resp.contains("<svg><circle r='5'/></svg>"));

        let mut bad_stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(bad_stream, "GET /p/invalid/x.html HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut bad = String::new();
        bad_stream.read_to_string(&mut bad).unwrap();
        assert!(bad.starts_with("HTTP/1.1 404 Not Found"));
    }

    #[test]
    fn wrap_visual_snippet_handles_svg_fragment_and_full_html() {
        let svg = wrap_visual_snippet("svg", "<svg></svg>");
        assert!(svg.contains("<svg></svg>"));
        assert!(svg.contains("background:#141416"));

        let frag = wrap_visual_snippet("html", "<div>hi</div>");
        assert!(frag.contains("<div>hi</div>"));
        assert!(frag.contains("<!doctype html>"));

        let full = wrap_visual_snippet("html", "<!DOCTYPE html><html><body>ok</body></html>");
        assert_eq!(full, "<!DOCTYPE html><html><body>ok</body></html>");
    }

    #[test]
    fn office_template_round_trips_through_html_preview() {
        let dir = std::env::temp_dir().join(format!("rcodex-office-test-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let docx = dir.join("sample.docx");
        write_office_template(&docx, "docx").unwrap();
        let html = convert_office_to_html(&docx).unwrap();
        assert!(html.contains("New Document"));

        let xlsx = dir.join("sheet.xlsx");
        write_office_template(&xlsx, "xlsx").unwrap();
        let xhtml = convert_office_to_html(&xlsx).unwrap();
        assert!(xhtml.contains("sheet1.xml"));
        let _ = fs::remove_dir_all(&dir);
    }
}
