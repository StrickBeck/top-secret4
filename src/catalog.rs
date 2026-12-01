//! Каталог книг. catalog.json вшит в программу; PDF и обложки читаются из папки с книгами.
//! «Рабочая» книга — та, чей PDF-файл реально лежит в папке.

use serde::Deserialize;
use std::path::{Path, PathBuf};

const CATALOG_JSON: &str = include_str!("../catalog.json");

#[derive(Deserialize, Clone, Debug)]
pub struct LibraryMeta {
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub target_count: usize,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Category {
    pub id: String,
    pub title: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Book {
    pub id: String,
    pub category: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    pub author: String,
    #[serde(default)]
    pub description: String,
    /// Путь к PDF относительно папки с книгами.
    pub pdf: String,
    /// Путь к обложке относительно папки с книгами (может отсутствовать).
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub pages: Option<u32>,
    /// true — в папке лежит только ознакомительный фрагмент книги.
    #[serde(default)]
    pub preview: bool,
}

#[derive(Deserialize)]
struct CatalogFile {
    library: LibraryMeta,
    categories: Vec<Category>,
    books: Vec<Book>,
}

pub struct Entry {
    pub book: Book,
    pub pdf_path: PathBuf,
    pub cover_path: Option<PathBuf>,
}

pub struct Library {
    pub meta: LibraryMeta,
    pub categories: Vec<Category>,
    pub entries: Vec<Entry>,
    pub root: PathBuf,
}

impl Library {
    pub fn load(configured_dir: &str) -> Library {
        let file: CatalogFile = serde_json::from_str(CATALOG_JSON).expect("catalog.json повреждён");
        let root = resolve_root(&file.books, configured_dir);
        let entries = file
            .books
            .into_iter()
            .map(|book| {
                let pdf_path = root.join(&book.pdf);
                let cover_path = book.cover.as_ref().map(|c| root.join(c));
                Entry {
                    book,
                    pdf_path,
                    cover_path,
                }
            })
            .collect();
        Library {
            meta: file.library,
            categories: file.categories,
            entries,
            root,
        }
    }

    pub fn find(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.book.id == id)
    }

    pub fn category_title(&self, id: &str) -> &str {
        self.categories
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.title.as_str())
            .unwrap_or("")
    }

    /// Книга рабочая, если её PDF существует на диске.
    pub fn is_available(&self, idx: usize) -> bool {
        self.entries
            .get(idx)
            .map(|e| e.pdf_path.is_file())
            .unwrap_or(false)
    }
}

fn count_present(root: &Path, books: &[Book]) -> usize {
    books.iter().filter(|b| root.join(&b.pdf).is_file()).count()
}

/// Ищем папку с книгами: из настроек, потом — родительские папки текущей
/// директории и exe-файла (программа лежит внутри «книги к форуму»).
fn resolve_root(books: &[Book], configured: &str) -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if !configured.trim().is_empty() {
        candidates.push(PathBuf::from(configured.trim()));
    }
    if let Ok(cwd) = std::env::current_dir() {
        for a in cwd.ancestors().take(5) {
            candidates.push(a.to_path_buf());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for a in dir.ancestors().take(6) {
                candidates.push(a.to_path_buf());
            }
        }
    }
    let mut best: Option<(usize, PathBuf)> = None;
    for c in candidates {
        let n = count_present(&c, books);
        if n > 0 && best.as_ref().map(|(bn, _)| n > *bn).unwrap_or(true) {
            best = Some((n, c));
        }
    }
    match best {
        Some((_, p)) => p,
        None => {
            if configured.trim().is_empty() {
                PathBuf::from("..")
            } else {
                PathBuf::from(configured.trim())
            }
        }
    }
}

pub fn plural(n: usize, one: &str, few: &str, many: &str) -> String {
    let m100 = n % 100;
    let m10 = n % 10;
    let word = if (11..=14).contains(&m100) {
        many
    } else if m10 == 1 {
        one
    } else if (2..=4).contains(&m10) {
        few
    } else {
        many
    };
    format!("{} {}", n, word)
}
