use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use ainsuca_library::{LibraryDb, scan_directory};
use ainsuca_online::StreamingItem;
use iced::widget::{button, column, container, progress_bar, row, scrollable, space, text};
use iced::{Alignment, Element, Length};

use crate::icons::{Icon, icon};
use crate::ui_types::sanitize_filename;
use crate::{AinsucaApp, Message, theme, truncate};

pub const MAX_CONCURRENT_DOWNLOADS: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Completed,
    Failed(String),
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub done: Arc<AtomicU64>,
    pub total: Arc<AtomicU64>,
}

impl DownloadProgress {
    pub fn new() -> Self {
        Self {
            done: Arc::new(AtomicU64::new(0)),
            total: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn snapshot(&self) -> (u64, Option<u64>) {
        let done = self.done.load(Ordering::Relaxed);
        let total = self.total.load(Ordering::Relaxed);
        (done, if total > 0 { Some(total) } else { None })
    }
}

#[derive(Debug, Clone)]
pub struct DownloadEntry {
    pub id: u64,
    pub key: String,
    pub item: StreamingItem,
    pub organize_in_library: bool,
    pub dest_dir: PathBuf,
    pub file_stem: String,
    pub dest_path: Option<PathBuf>,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub status: DownloadStatus,
    pub indexed: bool,
    pub importing: bool,
    pub index_error: Option<String>,
    pub cancel_flag: Arc<AtomicBool>,
    pub progress: DownloadProgress,
}

impl DownloadEntry {
    pub fn is_active(&self) -> bool {
        matches!(self.status, DownloadStatus::Downloading)
    }

    pub fn is_pending_or_active(&self) -> bool {
        matches!(
            self.status,
            DownloadStatus::Queued | DownloadStatus::Downloading
        )
    }

    pub fn is_finished(&self) -> bool {
        matches!(
            self.status,
            DownloadStatus::Completed | DownloadStatus::Failed(_) | DownloadStatus::Cancelled
        )
    }

    pub fn status_key(&self) -> &'static str {
        match self.status {
            DownloadStatus::Queued => "queued",
            DownloadStatus::Downloading => "downloading",
            DownloadStatus::Completed => "completed",
            DownloadStatus::Failed(_) => "failed",
            DownloadStatus::Cancelled => "cancelled",
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MiB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.0} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn album_folder_for_item(item: &StreamingItem) -> String {
    let is_album_source = item.source == "MusicMP3" || item.source == "Archive.org";
    if !is_album_source
        || item.meta.trim().is_empty()
        || item.meta.eq_ignore_ascii_case("MP3")
        || item.meta.to_lowercase().contains("itemprop=")
    {
        "Singles".to_string()
    } else {
        item.meta.clone()
    }
}

fn unique_copy_dest(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let base = dir.join(format!("{stem}.{ext}"));
    if !base.exists() {
        return base;
    }
    for n in 2..=999 {
        let cand = dir.join(format!("{stem} ({n}).{ext}"));
        if !cand.exists() {
            return cand;
        }
    }
    let id = std::process::id();
    dir.join(format!("{stem}-{id}.{ext}"))
}

/// Copia un archivo ya descargado hacia `<music_dir>/<Artista>/<Álbum>/<Título>.<ext>`
/// (sin sobrescribir existentes) y lo indexa en SQLite con `scan_directory`.
pub fn import_file_into_library(
    source_path: &Path,
    music_dir: &Path,
    item: &StreamingItem,
    db_path: &Path,
) -> Result<PathBuf, String> {
    if !source_path.is_file() {
        return Err("el archivo descargado ya no existe en disco".into());
    }
    if !music_dir.is_dir() {
        return Err("la carpeta de música configurada no existe".into());
    }

    let target_path = if source_path.starts_with(music_dir) {
        source_path.to_path_buf()
    } else {
        let artist_s = sanitize_filename(&item.artist, "Artista");
        let title_s = sanitize_filename(&item.title, "Cancion");
        let album_s = sanitize_filename(&album_folder_for_item(item), "Singles");
        let dest_dir = music_dir.join(&artist_s).join(&album_s);
        fs::create_dir_all(&dest_dir)
            .map_err(|e| format!("no se pudo crear carpeta de biblioteca: {e}"))?;
        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
            .unwrap_or("mp3");
        let final_path = unique_copy_dest(&dest_dir, &title_s, ext);
        let part_path = dest_dir.join(format!(".ainsuca-import-{}.{ext}.part", std::process::id()));
        if let Err(e) = fs::copy(source_path, &part_path) {
            let _ = fs::remove_file(&part_path);
            return Err(format!("no se pudo copiar a la biblioteca: {e}"));
        }
        if let Err(e) = fs::rename(&part_path, &final_path) {
            let _ = fs::remove_file(&part_path);
            return Err(format!("no se pudo mover a destino final: {e}"));
        }
        final_path
    };

    let parent = target_path
        .parent()
        .ok_or_else(|| "ruta de biblioteca inválida".to_string())?;
    let mut db =
        LibraryDb::open(db_path).map_err(|e| format!("no se pudo abrir la biblioteca: {e}"))?;
    scan_directory(&mut db, parent, false)
        .map_err(|e| format!("no se pudo indexar el archivo en SQLite: {e}"))?;
    Ok(target_path)
}

impl AinsucaApp {
    pub(crate) fn view_downloads_tab(&self, is_mobile: bool) -> Element<'_, Message> {
        let active_n = self.downloads.iter().filter(|d| d.is_active()).count();
        let queued_n = self
            .downloads
            .iter()
            .filter(|d| matches!(d.status, DownloadStatus::Queued))
            .count();
        let done_n = self
            .downloads
            .iter()
            .filter(|d| matches!(d.status, DownloadStatus::Completed))
            .count();
        let fail_n = self
            .downloads
            .iter()
            .filter(|d| matches!(d.status, DownloadStatus::Failed(_) | DownloadStatus::Cancelled))
            .count();
        let has_finished = self.downloads.iter().any(|d| d.is_finished());

        let mut header_actions = row![].spacing(6).align_y(Alignment::Center);
        if fail_n > 0 {
            header_actions = header_actions.push(
                button(text("Reintentar fallidas").size(theme::fs(11.5)))
                    .padding([6, 11])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::RetryFailedDownloads),
            );
        }
        if has_finished {
            header_actions = header_actions.push(
                button(text("Limpiar finalizadas").size(theme::fs(11.5)))
                    .padding([6, 11])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::ClearFinishedDownloads),
            );
        }

        let summary_text = format!(
            "{active_n} descargando · {queued_n} en cola · {done_n} completadas · {fail_n} fallidas/canceladas"
        );
        let header: Element<'_, Message> = if is_mobile {
            column![
                text("Cola de descargas")
                    .size(theme::fs(16.0))
                    .color(theme::TEXT_PRIMARY),
                text(summary_text)
                    .size(theme::fs(11.0))
                    .color(theme::TEXT_SECONDARY),
                header_actions,
            ]
            .spacing(6)
            .into()
        } else {
            row![
                column![
                    text("Cola de descargas")
                        .size(theme::fs(18.0))
                        .color(theme::TEXT_PRIMARY),
                    text(summary_text)
                        .size(theme::fs(11.5))
                        .color(theme::TEXT_SECONDARY),
                ]
                .spacing(2),
                space::horizontal().width(Length::Fill),
                header_actions,
            ]
            .align_y(Alignment::Center)
            .into()
        };

        if self.downloads.is_empty() {
            return column![
                header,
                container(
                    column![
                        icon(Icon::Download, 28.0, theme::TEXT_MUTED),
                        text("No hay descargas en la cola todavía.")
                            .size(theme::fs(13.5))
                            .color(theme::TEXT_SECONDARY),
                        text("Pulsa el ícono de descarga en cualquier canción de Streaming para añadirla aquí y seguir su progreso.")
                            .size(theme::fs(11.5))
                            .color(theme::TEXT_MUTED),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center)
                )
                .padding(28)
                .width(Length::Fill)
                .center_x(Length::Fill)
                .style(theme::bento_card_style),
            ]
            .spacing(12)
            .height(Length::Fill)
            .into();
        }

        let mut list = column![].spacing(8);
        for d in self.downloads.iter().rev() {
            let (status_label, status_color) = match &d.status {
                DownloadStatus::Queued => ("En cola".to_string(), theme::TEXT_SECONDARY),
                DownloadStatus::Downloading => {
                    let s = match d.bytes_total {
                        Some(tot) if tot > 0 => {
                            let pct = ((d.bytes_done as f64 / tot as f64) * 100.0).min(100.0);
                            format!(
                                "Descargando · {} / {} ({pct:.0}%)",
                                format_bytes(d.bytes_done),
                                format_bytes(tot)
                            )
                        }
                        _ => format!("Descargando · {}", format_bytes(d.bytes_done)),
                    };
                    (s, theme::accent_light())
                }
                DownloadStatus::Completed => {
                    if d.importing {
                        (
                            "Importando a Biblioteca…".to_string(),
                            theme::accent_light(),
                        )
                    } else if d.indexed {
                        (
                            format!("Completada · {} · En Biblioteca", format_bytes(d.bytes_done)),
                            theme::ACCENT_EMERALD,
                        )
                    } else if let Some(ref ie) = d.index_error {
                        (
                            format!(
                                "Descargada ({}) · Error al indexar: {}",
                                format_bytes(d.bytes_done),
                                truncate(ie, 42)
                            ),
                            theme::ACCENT_CORAL,
                        )
                    } else {
                        (
                            format!("Descargada · {} · Sin importar", format_bytes(d.bytes_done)),
                            theme::TEXT_SECONDARY,
                        )
                    }
                }
                DownloadStatus::Failed(err) => {
                    (format!("Error: {}", truncate(err, 64)), theme::ACCENT_CORAL)
                }
                DownloadStatus::Cancelled => ("Cancelada".to_string(), theme::TEXT_MUTED),
            };

            let dest_badge = if d.indexed || d.organize_in_library {
                "Biblioteca"
            } else {
                "Descargas"
            };

            let mut actions = row![].spacing(6).align_y(Alignment::Center);
            match d.status {
                DownloadStatus::Queued | DownloadStatus::Downloading => {
                    actions = actions.push(
                        button(text("Cancelar").size(theme::fs(11.0)))
                            .padding([5, 10])
                            .style(theme::toggle_pill_style(false))
                            .on_press(Message::CancelDownload(d.id)),
                    );
                }
                DownloadStatus::Completed => {
                    actions = actions.push(
                        button(
                            row![
                                icon(Icon::Play, 12.0, theme::INK_ON_LIGHT),
                                text("Reproducir").size(theme::fs(11.0)).color(theme::INK_ON_LIGHT),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                        )
                        .padding([5, 10])
                        .style(theme::hero_cta_button_style)
                        .on_press(Message::PlayDownloadedTrack(d.id)),
                    );
                    if !d.indexed && !d.importing {
                        actions = actions.push(
                            button(text("Importar a Biblioteca").size(theme::fs(11.0)))
                                .padding([5, 10])
                                .style(theme::toggle_pill_style(true))
                                .on_press(Message::ImportDownloadToLibrary(d.id)),
                        );
                    }
                    actions = actions.push(
                        button(text("Quitar").size(theme::fs(11.0)))
                            .padding([5, 9])
                            .style(theme::toggle_pill_style(false))
                            .on_press(Message::RemoveDownload(d.id)),
                    );
                }
                DownloadStatus::Failed(_) | DownloadStatus::Cancelled => {
                    actions = actions.push(
                        button(text("Reintentar").size(theme::fs(11.0)))
                            .padding([5, 10])
                            .style(theme::toggle_pill_style(true))
                            .on_press(Message::RetryDownload(d.id)),
                    );
                    actions = actions.push(
                        button(text("Quitar").size(theme::fs(11.0)))
                            .padding([5, 9])
                            .style(theme::toggle_pill_style(false))
                            .on_press(Message::RemoveDownload(d.id)),
                    );
                }
            }

            let progress_val: Option<f32> = match d.status {
                DownloadStatus::Downloading => Some(match d.bytes_total {
                    Some(tot) if tot > 0 => ((d.bytes_done as f32 / tot as f32) * 100.0).clamp(2.0, 100.0),
                    _ => ((d.bytes_done / (64 * 1024)) % 100) as f32,
                }),
                DownloadStatus::Completed => Some(100.0),
                _ => None,
            };

            let mut card_col = column![
                row![
                    column![
                        text(truncate(&d.item.title, if is_mobile { 30 } else { 48 }))
                            .size(theme::fs(13.5))
                            .color(theme::TEXT_PRIMARY),
                        text(format!(
                            "{} · {} · Destino: {}",
                            truncate(&d.item.artist, 26),
                            d.item.source,
                            dest_badge
                        ))
                        .size(theme::fs(11.0))
                        .color(theme::TEXT_MUTED),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(status_label)
                    .size(theme::fs(11.5))
                    .color(status_color),
            ]
            .spacing(6);

            if let Some(pv) = progress_val {
                card_col = card_col.push(
                    progress_bar(0.0..=100.0, pv)
                        .girth(4.0),
                );
            }
            if let Some(ref p) = d.dest_path {
                card_col = card_col.push(
                    text(truncate(&p.to_string_lossy(), if is_mobile { 44 } else { 78 }))
                        .size(theme::fs(10.0))
                        .color(theme::TEXT_MUTED),
                );
            }
            card_col = card_col.push(actions);

            list = list.push(
                container(card_col)
                    .padding([11, 14])
                    .width(Length::Fill)
                    .style(theme::bento_card_style),
            );
        }

        column![
            header,
            scrollable(list)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into()
    }
}
