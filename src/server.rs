//! Встроенный сервер: страницы для телефона, PDF с поддержкой Range и обложки.
//! Телефон открывает адрес из QR-кода (`/b/<id>`), видит книгу и читает её в браузере.
//! Файлы отдаются только по id из каталога — путь из адреса никогда не используется.

use crate::catalog::{plural, Entry, Library};
use crate::covers;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const T_LAYOUT: &str = include_str!("../web/layout.html");
const T_LIBRARY: &str = include_str!("../web/library.html");
const T_BOOK: &str = include_str!("../web/book.html");
const T_READER: &str = include_str!("../web/reader.html");
const T_404: &str = include_str!("../web/notfound.html");

const CSS_TOKENS: &str = include_str!("../web/tokens.css");
const CSS_BASE: &str = include_str!("../web/base.css");
const CSS_STYLE: &str = include_str!("../web/style.css");
const JS_APP: &str = include_str!("../web/app.js");
const JS_READER: &str = include_str!("../web/reader.js");

const FONT_LORA: &[u8] = include_bytes!("../web/fonts/Lora-Regular.woff");
const FONT_INTER: &[u8] = include_bytes!("../web/fonts/Inter-Regular.woff");
const FONT_INTER_MEDIUM: &[u8] = include_bytes!("../web/fonts/Inter-Medium.woff");

struct Shared {
    lib: Arc<Library>,
    thumbs: Mutex<HashMap<String, Arc<Vec<u8>>>>,
    vendor_dir: PathBuf,
}

/// Адрес этого компьютера в локальной сети (пакеты при этом не отправляются).
pub fn lan_ip() -> String {
    use std::net::UdpSocket;
    UdpSocket::bind("0.0.0.0:0")
        .ok()
        .and_then(|s| {
            s.connect("8.8.8.8:80").ok()?;
            s.local_addr().ok()
        })
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

/// Запускает сервер в фоновых потоках и возвращает порт, который удалось занять.
pub fn start(lib: Arc<Library>, first_port: u16) -> Result<u16, String> {
    let mut last_err = String::from("нет свободных портов");
    for port in first_port..first_port.saturating_add(20) {
        match Server::http(("0.0.0.0", port)) {
            Ok(server) => {
                let server = Arc::new(server);
                let shared = Arc::new(Shared {
                    lib: lib.clone(),
                    thumbs: Mutex::new(HashMap::new()),
                    vendor_dir: find_vendor_dir(),
                });
                for _ in 0..8 {
                    let server = server.clone();
                    let shared = shared.clone();
                    std::thread::spawn(move || loop {
                        match server.recv() {
                            Ok(rq) => handle(rq, &shared),
                            Err(_) => break,
                        }
                    });
                }
                return Ok(port);
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    Err(last_err)
}

/// web/vendor — сюда можно положить pdf.min.js и pdf.worker.min.js для чтения без интернета.
fn find_vendor_dir() -> PathBuf {
    // exe может лежать и в папке проекта, и прямо в папке с книгами (build_exe.bat кладёт его туда).
    let mut candidates = vec![
        PathBuf::from("web/vendor"),
        PathBuf::from("QYZYLJAR_LIBRARY/web/vendor"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        for a in exe.ancestors().skip(1).take(5) {
            candidates.push(a.join("web").join("vendor"));
            candidates.push(a.join("QYZYLJAR_LIBRARY").join("web").join("vendor"));
        }
    }
    candidates
        .iter()
        .find(|p| p.is_dir())
        .cloned()
        .unwrap_or_else(|| PathBuf::from("web/vendor"))
}

fn handle(rq: Request, sh: &Shared) {
    if !matches!(rq.method(), Method::Get | Method::Head) {
        return send_text(rq, 405, "Method Not Allowed");
    }
    let url = rq.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();
    let trimmed = path.trim_matches('/');
    let parts: Vec<&str> = trimmed.split('/').collect();
    match parts.as_slice() {
        [""] => page_library(rq, sh),
        ["b", id] => page_book(rq, sh, id),
        ["read", id] => page_reader(rq, sh, id),
        ["pdf", id] => serve_pdf(rq, sh, id),
        ["cover", id] => serve_cover(rq, sh, id),
        ["static", "vendor", name] => serve_vendor(rq, sh, name),
        ["static", name] => serve_static(rq, name),
        ["api", "books"] => api_books(rq, sh),
        ["health"] => send_text(rq, 200, "ok"),
        _ => not_found(rq),
    }
}

// ───────────────────────────── шаблоны ─────────────────────────────

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Подставляет {{ключ}} за один проход; неизвестные ключи дают пустую строку.
fn render(tpl: &str, vars: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(tpl.len() + 2048);
    let mut rest = tpl;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        match after.find("}}") {
            Some(j) => {
                let key = &after[..j];
                if let Some((_, v)) = vars.iter().find(|(k, _)| *k == key) {
                    out.push_str(v);
                }
                rest = &after[j + 2..];
            }
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn page(title: &str, body_class: &str, body: String, scripts: &str) -> String {
    render(
        T_LAYOUT,
        &[
            ("title", esc(title)),
            ("bodyclass", body_class.to_string()),
            ("body", body),
            ("scripts", scripts.to_string()),
        ],
    )
}

fn cover_html(e: &Entry) -> String {
    let ph = format!("<span class=\"ph\">{}</span>", esc(&e.book.title));
    let has_cover = e.cover_path.as_ref().map(|p| p.is_file()).unwrap_or(false);
    if has_cover {
        format!(
            "<img src=\"/cover/{}\" alt=\"\" loading=\"lazy\" decoding=\"async\" width=\"360\" height=\"540\" onerror=\"this.remove()\">{}",
            esc(&e.book.id),
            ph
        )
    } else {
        ph
    }
}

fn page_library(rq: Request, sh: &Shared) {
    let lib = &sh.lib;
    let mut cards = String::new();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut total = 0usize;
    let mut full = 0usize;
    for (i, e) in lib.entries.iter().enumerate() {
        if !lib.is_available(i) {
            continue;
        }
        total += 1;
        *counts.entry(e.book.category.as_str()).or_insert(0) += 1;
        let badge = if e.book.preview {
            "<span class=\"badge\">Фрагмент</span>".to_string()
        } else {
            full += 1;
            "<span class=\"badge full\">Полный текст</span>".to_string()
        };
        let q = format!("{} {}", e.book.title, e.book.author).to_lowercase();
        cards.push_str(&format!(
            "<li class=\"card\" data-cat=\"{cat}\" data-q=\"{q}\"><a href=\"/b/{id}\"><span class=\"sheet\"><span class=\"cover\" data-slot>{cover}</span></span><h2 class=\"card-title\">{title}</h2><p class=\"card-author\">{author}</p>{badge}</a></li>\n",
            cat = esc(&e.book.category),
            q = esc(&q),
            id = esc(&e.book.id),
            cover = cover_html(e),
            title = esc(&e.book.title),
            author = esc(&e.book.author),
            badge = badge,
        ));
    }
    let mut chips = format!(
        "<button type=\"button\" class=\"chip\" data-cat=\"\" aria-pressed=\"true\">Все <span class=\"num\">{}</span></button>",
        total
    );
    for c in &lib.categories {
        let n = counts.get(c.id.as_str()).copied().unwrap_or(0);
        if n > 0 {
            chips.push_str(&format!(
                "<button type=\"button\" class=\"chip\" data-cat=\"{}\" aria-pressed=\"false\">{} <span class=\"num\">{}</span></button>",
                esc(&c.id),
                esc(&c.title),
                n
            ));
        }
    }
    let body = render(
        T_LIBRARY,
        &[
            ("lib_name", esc(&lib.meta.name)),
            ("lib_title", esc(&lib.meta.title)),
            ("count", plural(total, "книга", "книги", "книг")),
            (
                "full_count",
                plural(
                    full,
                    "с полным текстом",
                    "с полным текстом",
                    "с полным текстом",
                ),
            ),
            ("chips", chips),
            ("cards", cards),
        ],
    );
    send_html(
        rq,
        200,
        page(
            &lib.meta.title,
            "p-library",
            body,
            "<script src=\"/static/app.js\" defer></script>",
        ),
    );
}

fn paragraphs(text: &str) -> String {
    text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .map(|l| format!("<p>{}</p>", esc(l)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn page_book(rq: Request, sh: &Shared, id: &str) {
    let lib = &sh.lib;
    let Some(e) = lib.find(id) else {
        return not_found(rq);
    };
    let idx = lib
        .entries
        .iter()
        .position(|x| x.book.id == e.book.id)
        .unwrap_or(0);
    let available = lib.is_available(idx);
    let b = &e.book;
    let mut meta = Vec::new();
    meta.push(if b.preview {
        "Фрагмент".to_string()
    } else {
        "Полный текст".to_string()
    });
    if let Some(p) = b.pages {
        meta.push(format!("{} стр. в файле", p));
    }
    let actions = if available {
        format!(
            "<a class=\"btn primary\" href=\"/read/{id}\">Читать</a><a class=\"btn\" href=\"/pdf/{id}.pdf\">Открыть PDF</a>",
            id = esc(&b.id)
        )
    } else {
        "<p class=\"note\">Файл этой книги пока не добавлен в библиотеку.</p>".to_string()
    };
    let note = if available && b.preview {
        "<p class=\"note\">В библиотеке лежит ознакомительный фрагмент книги, а не весь текст.</p>"
            .to_string()
    } else {
        String::new()
    };
    let subtitle = match b.subtitle.as_deref() {
        Some(s) if !s.trim().is_empty() => format!("<p class=\"subtitle\">{}</p>", esc(s)),
        _ => String::new(),
    };
    let body = render(
        T_BOOK,
        &[
            ("lib_name", esc(&lib.meta.name)),
            ("cover", cover_html(e)),
            ("category", esc(lib.category_title(&b.category))),
            ("title", esc(&b.title)),
            ("subtitle", subtitle),
            ("author", esc(&b.author)),
            ("meta", esc(&meta.join(" · "))),
            ("actions", actions),
            ("note", note),
            ("description", paragraphs(&b.description)),
        ],
    );
    send_html(rq, 200, page(&b.title, "p-book", body, ""));
}

fn page_reader(rq: Request, sh: &Shared, id: &str) {
    let lib = &sh.lib;
    let Some(e) = lib.find(id) else {
        return not_found(rq);
    };
    let idx = lib
        .entries
        .iter()
        .position(|x| x.book.id == e.book.id)
        .unwrap_or(0);
    if !lib.is_available(idx) {
        return not_found(rq);
    }
    let body = render(
        T_READER,
        &[("id", esc(&e.book.id)), ("title", esc(&e.book.title))],
    );
    send_html(
        rq,
        200,
        page(
            &e.book.title,
            "p-reader",
            body,
            "<script src=\"/static/reader.js\" defer></script>",
        ),
    );
}

fn api_books(rq: Request, sh: &Shared) {
    let lib = &sh.lib;
    let list: Vec<serde_json::Value> = lib
        .entries
        .iter()
        .enumerate()
        .filter(|(i, _)| lib.is_available(*i))
        .map(|(_, e)| {
            serde_json::json!({
                "id": e.book.id,
                "title": e.book.title,
                "author": e.book.author,
                "category": e.book.category,
                "preview": e.book.preview,
                "url": format!("/b/{}", e.book.id),
            })
        })
        .collect();
    let body = serde_json::to_vec(&list).unwrap_or_default();
    send_bytes(rq, "application/json; charset=utf-8", body, "no-cache");
}

// ───────────────────────────── файлы ─────────────────────────────

fn serve_static(rq: Request, name: &str) {
    let (ctype, bytes): (&str, &[u8]) = match name {
        "tokens.css" => ("text/css; charset=utf-8", CSS_TOKENS.as_bytes()),
        "base.css" => ("text/css; charset=utf-8", CSS_BASE.as_bytes()),
        "style.css" => ("text/css; charset=utf-8", CSS_STYLE.as_bytes()),
        "app.js" => ("text/javascript; charset=utf-8", JS_APP.as_bytes()),
        "reader.js" => ("text/javascript; charset=utf-8", JS_READER.as_bytes()),
        "Lora-Regular.woff" => ("font/woff", FONT_LORA),
        "Inter-Regular.woff" => ("font/woff", FONT_INTER),
        "Inter-Medium.woff" => ("font/woff", FONT_INTER_MEDIUM),
        _ => return not_found(rq),
    };
    send_bytes(rq, ctype, bytes.to_vec(), "public, max-age=3600");
}

fn serve_vendor(rq: Request, sh: &Shared, name: &str) {
    let ok = !name.is_empty()
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_');
    if !ok {
        return not_found(rq);
    }
    let ctype = if name.ends_with(".js") || name.ends_with(".mjs") {
        "text/javascript; charset=utf-8"
    } else if name.ends_with(".map") || name.ends_with(".json") {
        "application/json"
    } else {
        "application/octet-stream"
    };
    match std::fs::read(sh.vendor_dir.join(name)) {
        Ok(bytes) => send_bytes(rq, ctype, bytes, "public, max-age=86400"),
        Err(_) => not_found(rq),
    }
}

fn serve_cover(rq: Request, sh: &Shared, id: &str) {
    let Some(e) = sh.lib.find(id) else {
        return not_found(rq);
    };
    let Some(cover_path) = e.cover_path.as_ref() else {
        return not_found(rq);
    };
    let cached = sh.thumbs.lock().ok().and_then(|g| g.get(id).cloned());
    if let Some(b) = cached {
        return send_bytes(rq, "image/jpeg", (*b).clone(), "public, max-age=86400");
    }
    let bytes = covers::load_thumb(cover_path).and_then(|im| covers::to_jpeg(&im));
    match bytes {
        Some(b) => {
            if let Ok(mut g) = sh.thumbs.lock() {
                g.insert(id.to_string(), Arc::new(b.clone()));
            }
            send_bytes(rq, "image/jpeg", b, "public, max-age=86400");
        }
        None => not_found(rq),
    }
}

enum RangeSel {
    Full,
    Part(u64, u64),
    Bad,
}

fn parse_range(v: &str, len: u64) -> RangeSel {
    let Some(spec) = v.trim().strip_prefix("bytes=") else {
        return RangeSel::Full;
    };
    let spec = spec.split(',').next().unwrap_or("").trim();
    let Some((a, b)) = spec.split_once('-') else {
        return RangeSel::Full;
    };
    if len == 0 {
        return RangeSel::Full;
    }
    let (start, end) = if a.is_empty() {
        let n: u64 = match b.trim().parse() {
            Ok(n) => n,
            Err(_) => return RangeSel::Full,
        };
        if n == 0 {
            return RangeSel::Bad;
        }
        (len.saturating_sub(n), len - 1)
    } else {
        let s: u64 = match a.trim().parse() {
            Ok(n) => n,
            Err(_) => return RangeSel::Full,
        };
        let e: u64 = if b.trim().is_empty() {
            len - 1
        } else {
            match b.trim().parse::<u64>() {
                Ok(n) => n.min(len - 1),
                Err(_) => return RangeSel::Full,
            }
        };
        (s, e)
    };
    if start >= len || start > end {
        RangeSel::Bad
    } else {
        RangeSel::Part(start, end)
    }
}

fn pct_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn serve_pdf(rq: Request, sh: &Shared, id: &str) {
    let id = id.strip_suffix(".pdf").unwrap_or(id);
    let Some(e) = sh.lib.find(id) else {
        return not_found(rq);
    };
    let mut file = match File::open(&e.pdf_path) {
        Ok(f) => f,
        Err(_) => return not_found(rq),
    };
    let len = match file.metadata() {
        Ok(m) => m.len(),
        Err(_) => return send_text(rq, 500, "Не удалось прочитать файл"),
    };
    let range_header = rq
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .map(|h| h.value.as_str().to_string());
    let sel = match range_header {
        Some(v) => parse_range(&v, len),
        None => RangeSel::Full,
    };
    let disposition = format!(
        "inline; filename=\"{}.pdf\"; filename*=UTF-8''{}.pdf",
        e.book.id,
        pct_encode(&e.book.title)
    );
    let mut headers = vec![
        hdr("Content-Type", "application/pdf"),
        hdr("Accept-Ranges", "bytes"),
        hdr("Content-Disposition", &disposition),
        hdr("Cache-Control", "public, max-age=600"),
        hdr("X-Content-Type-Options", "nosniff"),
    ];
    match sel {
        RangeSel::Full => {
            let resp = Response::new(StatusCode(200), headers, file, Some(len as usize), None);
            let _ = rq.respond(resp);
        }
        RangeSel::Part(start, end) => {
            if file.seek(SeekFrom::Start(start)).is_err() {
                return send_text(rq, 500, "Не удалось прочитать файл");
            }
            let n = end - start + 1;
            headers.push(hdr(
                "Content-Range",
                &format!("bytes {}-{}/{}", start, end, len),
            ));
            let resp = Response::new(
                StatusCode(206),
                headers,
                file.take(n),
                Some(n as usize),
                None,
            );
            let _ = rq.respond(resp);
        }
        RangeSel::Bad => {
            let resp = Response::from_string("Range Not Satisfiable")
                .with_status_code(416)
                .with_header(hdr("Content-Range", &format!("bytes */{}", len)));
            let _ = rq.respond(resp);
        }
    }
}

// ───────────────────────────── ответы ─────────────────────────────

fn hdr(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("заголовок")
}

fn send_html(rq: Request, status: u16, body: String) {
    let resp = Response::from_string(body)
        .with_status_code(status)
        .with_header(hdr("Content-Type", "text/html; charset=utf-8"))
        .with_header(hdr("Cache-Control", "no-cache"));
    let _ = rq.respond(resp);
}

fn send_text(rq: Request, status: u16, body: &str) {
    let resp = Response::from_string(body.to_string())
        .with_status_code(status)
        .with_header(hdr("Content-Type", "text/plain; charset=utf-8"));
    let _ = rq.respond(resp);
}

fn send_bytes(rq: Request, ctype: &str, body: Vec<u8>, cache: &str) {
    let resp = Response::from_data(body)
        .with_header(hdr("Content-Type", ctype))
        .with_header(hdr("Cache-Control", cache))
        .with_header(hdr("X-Content-Type-Options", "nosniff"));
    let _ = rq.respond(resp);
}

fn not_found(rq: Request) {
    send_html(rq, 404, page("Не найдено", "p-404", T_404.to_string(), ""));
}
