//! Окно библиотеки: сетка обложек, поиск, разделы, карточка книги с QR-кодом.

use crate::catalog::{plural, Library};
use crate::qr::Qr;
use crate::settings::Settings;
use crate::{covers, server, theme};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, ColorImage, CursorIcon, Frame, Layout, Margin,
    Painter, Rect, RichText, Rounding, ScrollArea, Sense, Stroke, TextureHandle, TextureOptions,
    Ui, Vec2,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

const CARD_W: f32 = 176.0;
const CARD_H: f32 = 348.0;
const CARD_PAD: f32 = 12.0;
const COVER_H: f32 = 228.0;
const GAP: f32 = 20.0;

struct Thumb {
    tex: TextureHandle,
    size: Vec2,
}

pub struct App {
    lib: Arc<Library>,
    available: Vec<bool>,
    settings: Settings,
    base_input: String,
    lan_ip: String,
    server_port: Option<u16>,
    server_error: Option<String>,

    query: String,
    category: Option<String>,
    only_full: bool,
    selected: Option<usize>,
    show_addr: bool,

    thumbs: HashMap<usize, Thumb>,
    rx: mpsc::Receiver<(usize, ColorImage)>,
    qr_cache: RefCell<HashMap<String, Arc<Qr>>>,
    toast: Option<(String, Instant)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let settings = Settings::load();
        let lib = Arc::new(Library::load(&settings.books_dir));
        let (server_port, server_error) = match server::start(lib.clone(), settings.port) {
            Ok(p) => (Some(p), None),
            Err(e) => (None, Some(e)),
        };
        let available = (0..lib.entries.len())
            .map(|i| lib.is_available(i))
            .collect();
        let rx = spawn_loaders(&lib, &cc.egui_ctx);
        App {
            base_input: settings.base_url.clone(),
            lan_ip: server::lan_ip(),
            lib,
            available,
            settings,
            server_port,
            server_error,
            query: String::new(),
            category: None,
            only_full: false,
            selected: None,
            show_addr: false,
            thumbs: HashMap::new(),
            rx,
            qr_cache: RefCell::new(HashMap::new()),
            toast: None,
        }
    }

    // ───────────── данные ─────────────

    fn base_url(&self) -> String {
        let custom = self.settings.base_url.trim().trim_end_matches('/');
        if !custom.is_empty() {
            return custom.to_string();
        }
        format!(
            "http://{}:{}",
            self.lan_ip,
            self.server_port.unwrap_or(self.settings.port)
        )
    }

    fn book_url(&self, idx: usize) -> String {
        format!("{}/b/{}", self.base_url(), self.lib.entries[idx].book.id)
    }

    fn local_url(&self, idx: usize) -> String {
        format!(
            "http://127.0.0.1:{}/b/{}",
            self.server_port.unwrap_or(self.settings.port),
            self.lib.entries[idx].book.id
        )
    }

    fn qr_for(&self, idx: usize) -> Option<Arc<Qr>> {
        let url = self.book_url(idx);
        let mut cache = self.qr_cache.borrow_mut();
        if let Some(q) = cache.get(&url) {
            return Some(q.clone());
        }
        let q = Arc::new(Qr::new(&url)?);
        cache.insert(url, q.clone());
        Some(q)
    }

    fn visible(&self) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        self.lib
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                self.category
                    .as_deref()
                    .map_or(true, |c| e.book.category == c)
                    && (!self.only_full || !e.book.preview)
                    && (q.is_empty()
                        || e.book.title.to_lowercase().contains(&q)
                        || e.book.author.to_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn notify(&mut self, text: String) {
        self.toast = Some((text, Instant::now()));
    }

    fn rescan(&mut self) {
        self.available = (0..self.lib.entries.len())
            .map(|i| self.lib.is_available(i))
            .collect();
        let n = self.available.iter().filter(|a| **a).count();
        self.notify(format!(
            "Файлы проверены: доступно {}",
            plural(n, "книга", "книги", "книг")
        ));
    }

    fn export_one(&self, idx: usize, dir: &Path) -> Result<PathBuf, String> {
        let qr = self.qr_for(idx).ok_or("не удалось построить QR")?;
        let e = &self.lib.entries[idx];
        let path = dir.join(format!("{} {}.png", e.book.id, sanitize(&e.book.title)));
        qr.save_png(&path, 12)?;
        Ok(path)
    }

    fn export_all(&mut self) {
        let dir = PathBuf::from("QR");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.notify(format!("Не удалось создать папку QR: {}", e));
            return;
        }
        let mut ok = 0;
        for i in 0..self.lib.entries.len() {
            if self.available[i] && self.export_one(i, &dir).is_ok() {
                ok += 1;
            }
        }
        self.notify(format!(
            "Сохранено QR-кодов: {} (папка QR рядом с программой)",
            ok
        ));
    }

    fn poll_thumbs(&mut self, ctx: &egui::Context) {
        let mut got = false;
        for _ in 0..6 {
            match self.rx.try_recv() {
                Ok((i, img)) => {
                    let size = vec2(img.size[0] as f32, img.size[1] as f32);
                    let tex = ctx.load_texture(format!("cover-{}", i), img, TextureOptions::LINEAR);
                    self.thumbs.insert(i, Thumb { tex, size });
                    got = true;
                }
                Err(_) => break,
            }
        }
        if got {
            ctx.request_repaint();
        }
    }

    // ───────────── панели ─────────────

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top")
            .exact_height(60.0)
            .frame(
                Frame::none()
                    .fill(theme::PAPER_HI)
                    .inner_margin(Margin::symmetric(24.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(r, 0.0, theme::ACCENT);
                    ui.label(
                        RichText::new("QYZYLJAR CREATIVE CENTRE")
                            .font(theme::medium(12.5))
                            .color(theme::INK),
                    );
                    ui.add_space(12.0);
                    ui.label(RichText::new("Цифровая библиотека").font(theme::display(20.0)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.query)
                                .hint_text("Поиск: название или автор")
                                .desired_width(300.0)
                                .margin(vec2(10.0, 7.0)),
                        );
                    });
                });
                let r = ui.clip_rect();
                ui.painter().line_segment(
                    [
                        pos2(r.left(), r.bottom() - 0.5),
                        pos2(r.right(), r.bottom() - 0.5),
                    ],
                    Stroke::new(1.0_f32, theme::RULE),
                );
            });
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        let base = self.base_url();
        let server_ok = self.server_port.is_some();
        let server_err = self.server_error.clone();
        let toast = self.toast.as_ref().map(|t| t.0.clone());
        let mut do_export = false;
        let mut do_rescan = false;
        let mut open_addr = false;

        egui::TopBottomPanel::bottom("status")
            .exact_height(42.0)
            .frame(
                Frame::none()
                    .fill(theme::PAPER_HI)
                    .inner_margin(Margin::symmetric(24.0, 0.0)),
            )
            .show(ctx, |ui| {
                let r = ui.clip_rect();
                ui.painter().line_segment(
                    [pos2(r.left(), r.top() + 0.5), pos2(r.right(), r.top() + 0.5)],
                    Stroke::new(1.0_f32, theme::RULE),
                );
                ui.horizontal_centered(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    let color = if server_ok { theme::SUCCESS } else { theme::ERROR };
                    ui.painter().circle_filled(dot.center(), 4.0, color);
                    let text = if server_ok {
                        format!("Чтение с телефона: {}   ·   телефон и компьютер должны быть в одной Wi-Fi сети", base)
                    } else {
                        format!(
                            "Сервер чтения не запущен: {}",
                            server_err.unwrap_or_else(|| "неизвестная ошибка".into())
                        )
                    };
                    ui.label(RichText::new(text).font(theme::body(12.5)).color(theme::INK_2));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost_button(ui, "Обновить файлы").clicked() {
                            do_rescan = true;
                        }
                        if ghost_button(ui, "Экспорт всех QR").clicked() {
                            do_export = true;
                        }
                        if ghost_button(ui, "Адрес для QR…").clicked() {
                            open_addr = true;
                        }
                        if let Some(t) = &toast {
                            ui.label(RichText::new(t).font(theme::medium(12.5)).color(theme::FOCUS));
                        }
                    });
                });
            });

        if do_rescan {
            self.rescan();
        }
        if do_export {
            self.export_all();
        }
        if open_addr {
            self.show_addr = true;
        }
    }

    fn side_bar(&mut self, ctx: &egui::Context) {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut total = 0;
        for (i, e) in self.lib.entries.iter().enumerate() {
            if self.available[i] {
                total += 1;
                *counts.entry(e.book.category.as_str()).or_insert(0) += 1;
            }
        }
        let mut new_category: Option<Option<String>> = None;

        egui::SidePanel::left("sections")
            .exact_width(236.0)
            .resizable(false)
            .frame(Frame::none().fill(theme::PAPER).inner_margin(Margin {
                left: 14.0,
                right: 14.0,
                top: 20.0,
                bottom: 12.0,
            }))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new("РАЗДЕЛЫ")
                        .font(theme::medium(11.5))
                        .color(theme::MUTED),
                );
                ui.add_space(6.0);
                if nav_row(ui, "Все книги", total, self.category.is_none()) {
                    new_category = Some(None);
                }
                for c in &self.lib.categories {
                    let n = counts.get(c.id.as_str()).copied().unwrap_or(0);
                    if n == 0 {
                        continue;
                    }
                    let active = self.category.as_deref() == Some(c.id.as_str());
                    if nav_row(ui, &c.title, n, active) {
                        new_category = Some(Some(c.id.clone()));
                    }
                }
                ui.add_space(16.0);
                ui.checkbox(&mut self.only_full, "Только полный текст");
                let r = ui.clip_rect();
                ui.painter().line_segment(
                    [
                        pos2(r.right() - 0.5, r.top()),
                        pos2(r.right() - 0.5, r.bottom()),
                    ],
                    Stroke::new(1.0_f32, theme::RULE),
                );
            });

        if let Some(c) = new_category {
            self.category = c;
        }
    }

    fn detail_panel(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.selected else { return };
        if idx >= self.lib.entries.len() {
            self.selected = None;
            return;
        }
        let mut close = false;
        let mut copy_link = false;
        let mut open_local = false;
        let mut save_qr = false;
        let avail = self.available[idx];

        egui::SidePanel::right("detail")
            .exact_width(404.0)
            .resizable(false)
            .frame(
                Frame::none()
                    .fill(theme::PAPER_HI)
                    .stroke(Stroke::new(1.0_f32, theme::RULE))
                    .inner_margin(Margin::same(20.0)),
            )
            .show(ctx, |ui| {
                let e = &self.lib.entries[idx];
                let b = &e.book;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(self.lib.category_title(&b.category).to_uppercase())
                            .font(theme::medium(11.5))
                            .color(theme::MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost_button(ui, "Закрыть").clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(6.0);
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(132.0, 198.0), Sense::hover());
                        self.paint_cover(ui.painter(), rect, idx);
                        theme::paint_crop_marks(ui.painter(), rect, theme::ACCENT);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&b.title).font(theme::display(21.0)));
                            if let Some(s) = b.subtitle.as_deref() {
                                if !s.trim().is_empty() {
                                    ui.label(
                                        RichText::new(s).font(theme::body(13.0)).color(theme::INK_2),
                                    );
                                }
                            }
                            ui.add_space(4.0);
                            ui.label(RichText::new(&b.author).font(theme::medium(13.5)));
                            ui.add_space(4.0);
                            let kind = if b.preview { "Фрагмент" } else { "Полный текст" };
                            let pages = b
                                .pages
                                .map(|p| format!(" · {} стр. в файле", p))
                                .unwrap_or_default();
                            ui.label(
                                RichText::new(format!("{}{}", kind, pages))
                                    .font(theme::body(12.0))
                                    .color(theme::MUTED),
                            );
                        });
                    });
                    ui.add_space(14.0);

                    // ── QR ──
                    Frame::none()
                        .fill(theme::PAPER)
                        .stroke(Stroke::new(1.0_f32, theme::RULE))
                        .rounding(Rounding::same(theme::RADIUS))
                        .inner_margin(Margin::same(14.0))
                        .show(ui, |ui| {
                            if !avail {
                                ui.label(
                                    RichText::new("Файла этой книги нет в папке — QR-код не создаётся.")
                                        .color(theme::ERROR),
                                );
                                return;
                            }
                            ui.horizontal_top(|ui| {
                                match self.qr_for(idx) {
                                    Some(qr) => draw_qr(ui, &qr, 150.0),
                                    None => {
                                        ui.label("Не удалось построить QR");
                                    }
                                }
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("Наведите камеру телефона на QR-код — книга откроется в браузере.")
                                            .font(theme::body(13.0))
                                            .color(theme::INK_2),
                                    );
                                });
                            });
                            ui.add_space(8.0);
                            let mut url = self.book_url(idx);
                            ui.add(
                                egui::TextEdit::singleline(&mut url)
                                    .font(egui::FontId::monospace(11.5))
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                if primary_button(ui, "Открыть в браузере").clicked() {
                                    open_local = true;
                                }
                                if ghost_button(ui, "Копировать ссылку").clicked() {
                                    copy_link = true;
                                }
                                if ghost_button(ui, "Сохранить QR (PNG)").clicked() {
                                    save_qr = true;
                                }
                            });
                        });
                    ui.add_space(14.0);

                    for line in b.description.lines().map(str::trim).filter(|l| !l.is_empty()) {
                        ui.label(RichText::new(line).font(theme::body(13.5)).color(theme::INK_2));
                        ui.add_space(4.0);
                    }
                });
            });

        if close {
            self.selected = None;
        }
        if copy_link {
            let url = self.book_url(idx);
            ctx.output_mut(|o| o.copied_text = url);
            self.notify("Ссылка скопирована".to_string());
        }
        if open_local {
            ctx.open_url(egui::OpenUrl::new_tab(self.local_url(idx)));
        }
        if save_qr {
            let dir = PathBuf::from("QR");
            let result = std::fs::create_dir_all(&dir)
                .map_err(|e| e.to_string())
                .and_then(|_| self.export_one(idx, &dir));
            match result {
                Ok(p) => self.notify(format!("Сохранено: {}", p.display())),
                Err(e) => self.notify(format!("Не удалось сохранить QR: {}", e)),
            }
        }
    }

    fn center(&mut self, ctx: &egui::Context) {
        let idxs = self.visible();
        let mut clicked: Option<usize> = None;
        let total_available = self.available.iter().filter(|a| **a).count();
        let full = self
            .lib
            .entries
            .iter()
            .enumerate()
            .filter(|(i, e)| self.available[*i] && !e.book.preview)
            .count();
        let heading = match &self.category {
            Some(id) => self.lib.category_title(id).to_string(),
            None => "Все книги".to_string(),
        };

        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(theme::PAPER)
                    .inner_margin(Margin::symmetric(28.0, 22.0)),
            )
            .show(ctx, |ui| {
                theme::paint_dot_grid(ui.painter(), ui.clip_rect());

                ui.label(RichText::new(heading).font(theme::display(30.0)));
                let stats = format!(
                    "{} в библиотеке · {} с полным текстом · показано {}",
                    plural(total_available, "книга", "книги", "книг"),
                    full,
                    idxs.len()
                );
                ui.label(RichText::new(stats).font(theme::body(13.0)).color(theme::MUTED));
                ui.add_space(14.0);

                if total_available == 0 {
                    ui.label(
                        RichText::new("Папка с книгами не найдена")
                            .font(theme::display(22.0))
                            .color(theme::ERROR),
                    );
                    ui.label(format!(
                        "Искали рядом с программой, последний вариант: {}",
                        self.lib.root.display()
                    ));
                    ui.label("Положите программу внутрь папки «книги к форуму» или укажите путь в settings.json (books_dir).");
                    return;
                }
                if idxs.is_empty() {
                    ui.label(RichText::new("Ничего не найдено").font(theme::display(22.0)));
                    ui.label("Измените запрос или выберите другой раздел.");
                    return;
                }

                let avail_w = (ui.available_width() - 16.0).max(CARD_W);
                let cols = (((avail_w + GAP) / (CARD_W + GAP)).floor() as usize).max(1);
                let rows = (idxs.len() + cols - 1) / cols;
                let used = cols as f32 * CARD_W + (cols as f32 - 1.0) * GAP;
                let left_pad = ((avail_w - used) / 2.0 - GAP).max(0.0);

                ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, CARD_H, rows, |ui, range| {
                        for r in range {
                            ui.horizontal(|ui| {
                                ui.add_space(left_pad);
                                for c in 0..cols {
                                    let k = r * cols + c;
                                    if k >= idxs.len() {
                                        break;
                                    }
                                    let idx = idxs[k];
                                    if self.card(ui, idx).clicked() {
                                        clicked = Some(idx);
                                    }
                                }
                            });
                        }
                    });
            });

        if let Some(i) = clicked {
            self.selected = if self.selected == Some(i) {
                None
            } else {
                Some(i)
            };
        }
    }

    fn card(&self, ui: &mut Ui, idx: usize) -> egui::Response {
        let e = &self.lib.entries[idx];
        let avail = self.available[idx];
        let (rect, resp) = ui.allocate_exact_size(vec2(CARD_W, CARD_H), Sense::click());
        let selected = self.selected == Some(idx);
        let hovered = resp.hovered();
        let p = ui.painter();

        let border = if selected {
            theme::ACCENT
        } else if hovered {
            theme::INK
        } else {
            theme::RULE
        };
        p.rect(
            rect,
            Rounding::same(theme::RADIUS),
            theme::PAPER_HI,
            Stroke::new(if selected { 2.0 } else { 1.0_f32 }, border),
        );

        let cover = Rect::from_min_size(
            pos2(rect.left() + CARD_PAD, rect.top() + CARD_PAD),
            vec2(CARD_W - 2.0 * CARD_PAD, COVER_H),
        );
        self.paint_cover(p, cover, idx);
        let marks = if hovered || selected {
            theme::ACCENT
        } else {
            theme::MARK
        };
        theme::paint_crop_marks(p, cover, marks);

        let text_w = cover.width();
        paint_wrapped(
            p,
            pos2(cover.left(), cover.bottom() + 14.0),
            &e.book.title,
            theme::display(15.0),
            theme::INK,
            text_w,
            2,
        );
        paint_wrapped(
            p,
            pos2(cover.left(), cover.bottom() + 54.0),
            &e.book.author,
            theme::body(12.5),
            theme::MUTED,
            text_w,
            1,
        );

        let (label, color) = if !avail {
            ("Нет файла", theme::ERROR)
        } else if e.book.preview {
            ("Фрагмент", theme::INK_2)
        } else {
            ("Полный текст", theme::INK)
        };
        let galley = p.layout_no_wrap(label.to_owned(), theme::body(11.5), color);
        let bw = galley.size().x + 12.0;
        let badge = Rect::from_min_size(
            pos2(cover.left(), rect.bottom() - CARD_PAD - 18.0),
            vec2(bw, 18.0),
        );
        let badge_border = if avail && !e.book.preview {
            theme::INK
        } else {
            theme::RULE
        };
        p.rect_stroke(
            badge,
            Rounding::same(theme::RADIUS),
            Stroke::new(1.0_f32, badge_border),
        );
        p.galley(
            pos2(badge.left() + 6.0, badge.center().y - galley.size().y / 2.0),
            galley,
            color,
        );

        if !avail {
            p.rect_filled(
                rect,
                Rounding::same(theme::RADIUS),
                Color32::from_rgba_unmultiplied(241, 247, 248, 170),
            );
        }

        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if avail {
            resp.on_hover_ui(|ui| {
                ui.set_max_width(190.0);
                match self.qr_for(idx) {
                    Some(qr) => draw_qr(ui, &qr, 160.0),
                    None => {
                        ui.label("QR недоступен");
                    }
                }
                ui.label(
                    RichText::new("Наведите камеру телефона — книга откроется в браузере")
                        .font(theme::body(12.0))
                        .color(theme::INK_2),
                );
            })
        } else {
            resp
        }
    }

    /// Обложка из файла или типографская заглушка, если обложки нет.
    fn paint_cover(&self, p: &Painter, rect: Rect, idx: usize) {
        match self.thumbs.get(&idx) {
            Some(t) => {
                p.rect_filled(rect, 0.0, theme::PAPER_3);
                p.image(
                    t.tex.id(),
                    rect,
                    cover_uv(t.size, rect.size()),
                    Color32::WHITE,
                );
            }
            None => {
                p.rect_filled(rect, 0.0, theme::PAPER_3);
                let has_file = self.lib.entries[idx].cover_path.is_some();
                if !has_file || self.thumbs.len() >= self.lib.entries.len() {
                    // обложки нет вовсе — рисуем название, как на титуле
                    paint_wrapped(
                        p,
                        pos2(rect.left() + 12.0, rect.top() + 12.0),
                        &self.lib.entries[idx].book.title,
                        theme::display(rect.width() / 9.0),
                        theme::INK_2,
                        rect.width() - 24.0,
                        6,
                    );
                }
            }
        }
        p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, theme::RULE));
    }

    fn address_window(&mut self, ctx: &egui::Context) {
        if !self.show_addr {
            return;
        }
        let mut open = true;
        let mut apply = false;
        let mut reset = false;
        let hint = format!(
            "http://{}:{}",
            self.lan_ip,
            self.server_port.unwrap_or(self.settings.port)
        );
        egui::Window::new("Адрес для QR-кодов")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(
                    RichText::new(
                        "QR-коды ведут на этот адрес. По умолчанию — адрес компьютера в Wi-Fi сети. \
                         Если IP меняется или нужен доступ не из вашей сети, впишите постоянный адрес \
                         (например, туннель ngrok или адрес с закреплённым IP).",
                    )
                    .font(theme::body(13.0))
                    .color(theme::INK_2),
                );
                ui.add_space(8.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.base_input)
                        .hint_text(hint)
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Применить").clicked() {
                        apply = true;
                    }
                    if ghost_button(ui, "Сбросить").clicked() {
                        reset = true;
                    }
                });
            });
        if !open {
            self.show_addr = false;
        }
        if reset {
            self.base_input.clear();
            apply = true;
        }
        if apply {
            let mut v = self.base_input.trim().trim_end_matches('/').to_string();
            if !v.is_empty() && !v.starts_with("http://") && !v.starts_with("https://") {
                v = format!("http://{}", v);
            }
            self.base_input = v.clone();
            self.settings.base_url = v;
            match self.settings.save() {
                Ok(()) => self.notify("Адрес для QR сохранён".to_string()),
                Err(e) => self.notify(format!("Адрес применён, но не сохранён: {}", e)),
            }
            self.show_addr = false;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_thumbs(ctx);
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.selected = None;
        }
        if let Some((_, t)) = &self.toast {
            if t.elapsed() > Duration::from_millis(4000) {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }
        self.top_bar(ctx);
        self.status_bar(ctx);
        self.side_bar(ctx);
        self.detail_panel(ctx);
        self.center(ctx);
        self.address_window(ctx);
    }
}

// ───────────── вспомогательное ─────────────

fn spawn_loaders(lib: &Arc<Library>, ctx: &egui::Context) -> mpsc::Receiver<(usize, ColorImage)> {
    let (tx, rx) = mpsc::channel();
    let workers: usize = 3;
    for w in 0..workers {
        let tx = tx.clone();
        let lib = lib.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for (i, e) in lib.entries.iter().enumerate() {
                if i % workers != w {
                    continue;
                }
                let Some(path) = &e.cover_path else { continue };
                let Some(img) = covers::load_thumb(path) else {
                    continue;
                };
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let ci = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                if tx.send((i, ci)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
    }
    rx
}

/// Как object-fit: cover — обрезаем лишнее по краям, чтобы обложка заполнила рамку.
fn cover_uv(tex: Vec2, target: Vec2) -> Rect {
    let ta = target.x / target.y;
    let ia = tex.x / tex.y;
    if ia > ta {
        let w = ta / ia;
        let x0 = (1.0 - w) / 2.0;
        Rect::from_min_max(pos2(x0, 0.0), pos2(x0 + w, 1.0))
    } else {
        let h = ia / ta;
        let y0 = (1.0 - h) / 2.0;
        Rect::from_min_max(pos2(0.0, y0), pos2(1.0, y0 + h))
    }
}

fn paint_wrapped(
    p: &Painter,
    pos: egui::Pos2,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
    rows: usize,
) {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width);
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = false;
    let galley = p.layout_job(job);
    p.galley(pos, galley, color);
}

/// QR чёрным по белому с полями в 4 модуля; модули целого размера, подряд идущие склеены.
fn draw_qr(ui: &mut Ui, qr: &Qr, side: f32) {
    let quiet = 4usize;
    let n = qr.size + quiet * 2;
    let m = (side / n as f32).floor().max(1.0);
    let total = m * n as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(total, total), Sense::hover());
    let origin = pos2(rect.min.x.round(), rect.min.y.round());
    let p = ui.painter();
    p.rect_filled(
        Rect::from_min_size(origin, vec2(total, total)),
        0.0,
        Color32::WHITE,
    );
    for y in 0..qr.size {
        let mut x = 0;
        while x < qr.size {
            if !qr.is_dark(x, y) {
                x += 1;
                continue;
            }
            let start = x;
            while x < qr.size && qr.is_dark(x, y) {
                x += 1;
            }
            let min = pos2(
                origin.x + (start + quiet) as f32 * m,
                origin.y + (y + quiet) as f32 * m,
            );
            p.rect_filled(
                Rect::from_min_size(min, vec2((x - start) as f32 * m, m)),
                0.0,
                theme::INK,
            );
        }
    }
}

fn nav_row(ui: &mut Ui, label: &str, count: usize, active: bool) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    let p = ui.painter();
    if active {
        p.rect_filled(rect, Rounding::same(theme::RADIUS), theme::PAPER_2);
        p.rect_filled(
            Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
            0.0,
            theme::ACCENT,
        );
    } else if resp.hovered() {
        p.rect_filled(
            rect,
            Rounding::same(theme::RADIUS),
            theme::PAPER_2.gamma_multiply(0.6),
        );
    }
    let font = if active {
        theme::medium(13.5)
    } else {
        theme::body(13.5)
    };
    p.text(
        pos2(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        theme::INK,
    );
    p.text(
        pos2(rect.right() - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        theme::body(12.0),
        theme::MUTED,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn primary_button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .font(theme::medium(13.5))
                .color(theme::INK),
        )
        .fill(theme::ACCENT)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(theme::RADIUS))
        .min_size(vec2(0.0, 34.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

fn ghost_button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).font(theme::medium(12.5)))
            .fill(theme::PAPER_HI)
            .stroke(Stroke::new(1.0_f32, theme::MARK))
            .rounding(Rounding::same(theme::RADIUS))
            .min_size(vec2(0.0, 28.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

fn sanitize(title: &str) -> String {
    let s: String = title
        .chars()
        .map(|c| {
            if "\\/:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .take(60)
        .collect();
    s.trim().trim_end_matches('.').to_string()
}
