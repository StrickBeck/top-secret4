//! settings.json лежит рядом с программой (в текущей папке) и необязателен.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    /// Папка с книгами («книги к форуму»). Пусто — найти автоматически.
    pub books_dir: String,
    /// Порт встроенного сервера чтения. Если занят — берётся следующий свободный.
    pub port: u16,
    /// Адрес, который зашивается в QR-коды, например "http://192.168.1.50:8787"
    /// или адрес туннеля (ngrok и т.п.). Пусто — адрес компьютера в локальной сети.
    pub base_url: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            books_dir: String::new(),
            port: 8787,
            base_url: String::new(),
        }
    }
}

impl Settings {
    pub fn path() -> PathBuf {
        PathBuf::from("settings.json")
    }

    pub fn load() -> Settings {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(Self::path(), text).map_err(|e| e.to_string())
    }
}
