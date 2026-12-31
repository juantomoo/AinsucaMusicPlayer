mod agent_cli;
mod devtools_cli;
mod extra_cli;
mod tui;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use agent_cli::{
    FoldersCmd, LyricsCmd, PlaylistCmd, QueueCmd, RadioCmd, StreamCmd, default_socket_path,
    handle_discover, handle_folders, handle_info, handle_lyrics, handle_playlist, handle_queue,
    handle_radio, handle_stream, ipc_call, parse_seek_arg, parse_toggle_arg, print_val,
};
use devtools_cli::{UiCmd, handle_doctor, handle_ui, run_mcp_server};
use extra_cli::{
    CatalogCmd, PluginsCmd, TasteCmd, UpdateCmd, YtCmd, handle_catalog, handle_enrich,
    handle_plugins, handle_react, handle_resolve, handle_taste, handle_update, handle_yt,
};
use ainsuca_audio::{
    EQ_BAND_COUNT, EngineCommand, EngineHandle, PlayItem, PlaybackState, measure_file_loudness,
};
use ainsuca_library::{LibraryDb, Moodbar, find_duplicates, scan_directory};
use ainsuca_queue::PlayQueue;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};

#[derive(Parser)]
#[command(
    name = "ainsuca",
    version,
    about = "Ainsuca — Reproductor local/online en Rust puro + control IPC completo para agentes IA y scripts"
)]
struct Cli {
    /// Ruta a la base de datos SQLite de la biblioteca.
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    /// Ruta al socket Unix IPC de `ainsuca-desktop`.
    #[arg(long, global = true)]
    socket: Option<PathBuf>,

    /// Salida estructurada en JSON (ideal para agentes IA y automatización).
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Escanea un directorio de música de forma incremental.
    Scan {
        dir: PathBuf,
        /// Elimina entradas de la base de datos cuyos archivos ya no existan en `dir`.
        #[arg(long)]
        prune: bool,
    },
    /// Muestra estadísticas de la biblioteca indexada.
    Stats,
    /// Búsqueda instantánea FTS5 (título, artista, álbum, género).
    Search {
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Lista álbumes de la biblioteca local.
    Albums {
        #[arg(long)]
        query: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Lista pistas de la biblioteca local (por álbum, artista o todas).
    Tracks {
        #[arg(long)]
        album: Option<String>,
        #[arg(long)]
        artist: Option<String>,
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    /// Lista los artistas con más pistas.
    Artists {
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
    /// Detecta pistas duplicadas (solo lectura; nunca borra archivos).
    Duplicates {
        #[arg(long, default_value_t = 30)]
        limit: usize,
    },
    /// Analiza sonoridad EBU R128 en lote y guarda ReplayGain 2.0 en SQLite.
    Replaygain {
        /// Analiza también pistas que ya tengan ReplayGain guardado.
        #[arg(long)]
        all: bool,
        /// Número máximo de pistas a procesar en esta ejecución.
        #[arg(long)]
        limit: Option<usize>,
        /// Hilos paralelos (por defecto núcleos disponibles, máx. 8).
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Inspecciona y renderiza un Moodbar (.mood) buscando por ruta directa o por consulta FTS5.
    Mood {
        target: String,
        #[arg(long, default_value_t = 72)]
        width: usize,
    },
    /// Mide sonoridad EBU R128 (LUFS, LRA, True Peak y ReplayGain 2.0).
    Loudness { file: PathBuf },
    /// Reproduce uno o varios archivos locales con Symphonia 0.6 vía PipeWire.
    Play {
        files: Vec<PathBuf>,
        #[arg(long, default_value_t = 0.85)]
        volume: f32,
        #[arg(long)]
        seek_secs: Option<u64>,
        /// Detiene automáticamente tras N segundos (útil para pruebas).
        #[arg(long)]
        duration_secs: Option<u64>,
        /// Ganancias EQ (10 bandas separadas por coma, en dB, p.ej. 3,2,1,0,0,0,1,2,3,2).
        #[arg(long)]
        eq: Option<String>,
        /// Mezcla la lista de reproducción usando Fisher-Yates (ainsuca-queue).
        #[arg(long)]
        shuffle: bool,
        /// Aplica ReplayGain 2.0 desde la base de datos SQLite si la pista fue analizada.
        #[arg(long)]
        replaygain: bool,
    },
    /// Abre el reproductor interactivo de terminal (TUI) con Moodbar en color real y EQ.
    Tui,
    // --- Control en vivo de `ainsuca-desktop` vía IPC ---
    /// Estado actual del reproductor de escritorio (pista, progreso, volumen, EQ, cola).
    Status,
    /// Alterna reproducción / pausa en `ainsuca-desktop`.
    Toggle,
    /// Reanuda reproducción en `ainsuca-desktop`.
    Resume,
    /// Pausa reproducción en `ainsuca-desktop`.
    Pause,
    /// Detiene reproducción en `ainsuca-desktop`.
    Stop,
    /// Siguiente canción en `ainsuca-desktop`.
    Next,
    /// Canción anterior (o inicio) en `ainsuca-desktop`.
    Prev,
    /// Salta a `SEG`, `+SEG` o `-SEG` en `ainsuca-desktop`.
    Seek { target: String },
    /// Ajusta volumen (`0.0` a `1.5`) en `ainsuca-desktop`.
    Volume { value: f32 },
    /// Silencia/activa audio (`on`, `off`, `toggle`).
    Mute { state: Option<String> },
    /// Activa/desactiva aleatorio (`on`, `off`, `toggle`).
    Shuffle { state: Option<String> },
    /// Cambia repetición (`off`, `all`, `one`).
    Repeat { mode: String },
    /// Ajusta EQ (`Plano`, `Rock`, `Graves`, `Vocal`, `Electrónica` o 10 bandas CSV).
    Eq { value: String },
    /// Ajusta preamp en dB (`-12` a `+12`).
    Preamp { db: f32 },
    /// Activa/desactiva ReplayGain (`on`, `off`, `toggle`).
    Rg { state: Option<String> },
    /// Cambia vista en `ainsuca-desktop` (`home`, `now`, `lyrics`, `albums`, `tracks`, `artists`, `radio`, `stream`, `queue`, `eq`, `duplicates`, `settings`).
    Open { page: String },
    /// Trae la ventana de `ainsuca-desktop` al frente.
    Raise,
    /// Cierra limpiamente `ainsuca-desktop`.
    Quit,
    /// Muestra una notificación breve dentro de `ainsuca-desktop`.
    Notify { msg: String },
    /// Reproduce una canción local en `ainsuca-desktop` por ID, ruta o búsqueda FTS5.
    PlayTrack { target: String },
    /// Reproduce un álbum completo en `ainsuca-desktop`.
    PlayAlbum {
        album: String,
        #[arg(long, default_value = "")]
        artist: String,
    },
    /// Reproduce todas las canciones de un artista en `ainsuca-desktop`.
    PlayArtist { artist: String },
    /// Envía un comando JSON crudo al socket IPC (acceso universal para agentes IA).
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
    /// Gestiona las carpetas locales explícitas (agregar, quitar, listar, escanear).
    Folders {
        #[command(subcommand)]
        sub: FoldersCmd,
    },
    /// Gestión remota de la cola en `ainsuca-desktop`.
    Queue {
        #[command(subcommand)]
        sub: QueueCmd,
    },
    /// Gestión completa de playlists (CRUD, importar/exportar, sugeridas, reproducir).
    Playlist {
        #[command(subcommand)]
        sub: PlaylistCmd,
    },
    /// Radio en vivo (Radio Browser API y SomaFM).
    Radio {
        #[command(subcommand)]
        sub: RadioCmd,
    },
    /// Streaming abierto y descargas (MusicMP3, Audius, HearThis, Archive.org).
    Stream {
        #[command(subcommand)]
        sub: StreamCmd,
    },
    /// Letras sincronizadas (LRCLIB + SQLite offline + en vivo).
    Lyrics {
        #[command(subcommand)]
        sub: LyricsCmd,
    },
    /// Fotos y biografía/reseña de artista y álbum (Deezer + Wikipedia).
    Info {
        artist: String,
        #[arg(default_value = "")]
        album: String,
    },
    /// Descubrimiento de artistas, álbumes y canciones similares.
    Discover { seeds: Vec<String> },
    /// Marca como Me gusta (actual o indicando artista y título).
    Like {
        artist: Option<String>,
        title: Option<String>,
    },
    /// Marca como No me gusta (exclusión de mixes; disponible en modo fiesta).
    Dislike {
        artist: Option<String>,
        title: Option<String>,
    },
    /// Marca como Favorita (actual o indicando artista y título).
    Fav {
        artist: Option<String>,
        title: Option<String>,
    },
    /// Quita la reacción de una canción.
    Unreact {
        artist: Option<String>,
        title: Option<String>,
    },
    /// Perfil propio de gustos, Favoritas, No me gusta, mixes y sincronización JSON.
    Taste {
        #[command(subcommand)]
        sub: TasteCmd,
    },
    /// Catálogo global (tendencias, artistas, álbumes, playlists).
    Catalog {
        #[command(subcommand)]
        sub: CatalogCmd,
    },
    /// Gestión modular de plugins opcionales (ej. `yt-dlp`).
    Plugins {
        #[command(subcommand)]
        sub: PluginsCmd,
    },
    /// Búsqueda/playlists/streams externos (requiere plugin opcional `yt-dlp`).
    Yt {
        #[command(subcommand)]
        sub: YtCmd,
    },
    /// Resuelve el mejor stream real para una canción (MusicMP3 principal y fuentes abiertas).
    Resolve {
        artist: String,
        title: String,
        #[arg(long)]
        duration_ms: Option<u64>,
    },
    /// Comprueba o instala actualizaciones remotas desde GitHub Releases (SHA-256).
    Update {
        #[command(subcommand)]
        sub: UpdateCmd,
    },
    /// Enriquece metadatos y portada de un archivo local vía MusicBrainz + CAA.
    Enrich {
        target: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// Control y depuración autónoma de la GUI de `ainsuca-desktop` (snapshot, capturas PNG, resize, tema, acciones, logs).
    Ui {
        #[command(subcommand)]
        sub: UiCmd,
    },
    /// Diagnóstico completo del entorno en PC (audio, ffmpeg, pw-cat, DB, socket IPC, logs).
    Doctor,
    /// Inicia el servidor MCP stdio (JSON-RPC 2.0) para controlar y depurar la GUI de Ainsuca desde agentes de IA.
    Mcp,
}

fn default_db_path() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.is_empty()
        {
            return PathBuf::from(local).join("Ainsuca").join("library.db");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("ainsuca").join("library.db");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/ainsuca/library.db");
    }
    PathBuf::from("ainsuca-library.db")
}

fn format_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    let hours = mins / 60;
    if hours > 0 {
        format!("{hours}h {:02}m {:02}s", mins % 60, secs)
    } else {
        format!("{mins}:{secs:02}")
    }
}

fn parse_eq(raw: &str) -> Result<[f32; EQ_BAND_COUNT]> {
    let parts: Vec<f32> = raw
        .split(',')
        .map(|s| s.trim().parse::<f32>())
        .collect::<std::result::Result<Vec<_>, _>>()
        .context("EQ inválido: usa 10 números separados por coma")?;
    if parts.len() != EQ_BAND_COUNT {
        anyhow::bail!("EQ debe tener exactamente {EQ_BAND_COUNT} bandas");
    }
    let mut arr = [0.0_f32; EQ_BAND_COUNT];
    for (dst, val) in arr.iter_mut().zip(parts.into_iter()) {
        if !val.is_finite() || !(-12.0..=12.0).contains(&val) {
            anyhow::bail!("cada banda EQ debe ser finita y estar entre -12 y +12 dB (recibido: {val})");
        }
        *dst = val;
    }
    Ok(arr)
}

fn run_batch_replaygain(db: &mut LibraryDb, all: bool, limit: Option<usize>, jobs: Option<usize>) -> Result<()> {
    let targets = db.tracks_for_replaygain(!all, limit)?;
    let total = targets.len();
    if total == 0 {
        println!("Todas las pistas ya tienen ReplayGain 2.0 calculado.");
        return Ok(());
    }

    let workers = jobs
        .unwrap_or_else(|| {
            thread::available_parallelism()
                .map(|n| n.get().min(8))
                .unwrap_or(2)
        })
        .max(1)
        .min(total);

    println!("Ainsuca — Análisis EBU R128 en lote ({total} pistas, {workers} hilos)");
    println!("  (Guarda en SQLite cada 25 pistas; interrumpir con Ctrl+C conserva el progreso)");
    let started = Instant::now();
    let cursor = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let abort = std::sync::atomic::AtomicBool::new(false);
    let (res_tx, res_rx) = std::sync::mpsc::channel::<(i64, f64, f64)>();
    let errors: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let targets_arc = Arc::new(targets);

    let mut total_updated = 0usize;
    let mut pending_batch: Vec<(i64, f64, f64)> = Vec::with_capacity(25);
    let mut db_error: Option<anyhow::Error> = None;

    thread::scope(|s| {
        for _ in 0..workers {
            let targets_ref = Arc::clone(&targets_arc);
            let cursor_ref = &cursor;
            let done_ref = &done;
            let abort_ref = &abort;
            let tx = res_tx.clone();
            let errors_ref = &errors;
            s.spawn(move || {
                loop {
                    if abort_ref.load(Ordering::Relaxed) {
                        break;
                    }
                    let idx = cursor_ref.fetch_add(1, Ordering::Relaxed);
                    if idx >= total {
                        break;
                    }
                    let (id, path_str) = &targets_ref[idx];
                    match measure_file_loudness(Path::new(path_str)) {
                        Ok(r) if r.replaygain_gain_db.is_finite() => {
                            let peak = if r.true_peak_linear.is_finite() && r.true_peak_linear > 0.0
                            {
                                r.true_peak_linear
                            } else {
                                1.0
                            };
                            let _ = tx.send((*id, r.replaygain_gain_db, peak));
                        }
                        Ok(_) => {
                            errors_ref
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push(format!("{path_str}: LUFS no finito (silencio)"));
                        }
                        Err(e) => {
                            errors_ref
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push(format!("{path_str}: {e}"));
                        }
                    }
                    done_ref.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        drop(res_tx);

        for entry in res_rx {
            pending_batch.push(entry);
            if pending_batch.len() >= 25 {
                match db.update_replaygain_batch(&pending_batch) {
                    Ok(u) => {
                        total_updated += u;
                        pending_batch.clear();
                        let n = done.load(Ordering::Relaxed);
                        eprintln!("  Progreso: {n}/{total} (guardadas en DB: {total_updated})");
                    }
                    Err(e) => {
                        abort.store(true, Ordering::Relaxed);
                        db_error = Some(e.into());
                        break;
                    }
                }
            }
        }
    });

    if let Some(err) = db_error {
        return Err(err);
    }

    if !pending_batch.is_empty() {
        total_updated += db.update_replaygain_batch(&pending_batch)?;
    }
    let errs = errors
        .into_inner()
        .unwrap_or_else(|e| e.into_inner());

    println!(
        "Completado en {:.2} s — guardadas: {total_updated}/{total}",
        started.elapsed().as_secs_f64()
    );
    if !errs.is_empty() {
        println!("Omitidas por error ({}):", errs.len());
        for err in errs.iter().take(5) {
            println!("  - {err}");
        }
        if errs.len() > 5 {
            println!("  ... y {} más", errs.len() - 5);
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    if ainsuca_online::region::is_region_restricted_offline() {
        anyhow::bail!("Ainsuca no está disponible en tu región (IL) por política de distribución del proyecto.");
    }
    let cli = Cli::parse();
    let db_path = cli.db.unwrap_or_else(default_db_path);
    let socket = cli.socket.unwrap_or_else(default_socket_path);
    let as_json = cli.json;

    match cli.command {
        Commands::Scan { dir, prune } => {
            let mut db = LibraryDb::open(&db_path)?;
            let report = scan_directory(&mut db, &dir, prune)?;
            let stats = db.stats()?;
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "elapsed_ms": report.elapsed_ms,
                        "scanned_files": report.scanned_files,
                        "added_or_updated": report.added_or_updated,
                        "skipped_unchanged": report.skipped_unchanged,
                        "pruned_missing": report.pruned_missing,
                        "errors": report.errors,
                        "stats": stats,
                    }))?
                );
                return Ok(());
            }
            println!("Ainsuca — Escaneo completado en {} ms", report.elapsed_ms);
            println!("  Base de datos:       {}", db_path.display());
            println!("  Archivos hallados:   {}", report.scanned_files);
            println!("  Agregados/actualiz.: {}", report.added_or_updated);
            println!("  Sin cambios (skip):  {}", report.skipped_unchanged);
            println!("  Eliminados (prune):  {}", report.pruned_missing);
            println!("  Total en DB:         {}", stats.total_tracks);
            println!("  Con Moodbar (.mood): {}", stats.with_moodbar);
            println!("  Portada embebida:    {}", stats.with_embedded_cover);
            println!("  Portada en carpeta:  {}", stats.with_external_cover);
            println!("  Con ReplayGain tag:  {}", stats.with_replaygain);
            if !report.errors.is_empty() {
                println!("  Errores ({}):", report.errors.len());
                for err in report.errors.iter().take(5) {
                    println!("    - {err}");
                }
            }
        }
        Commands::Stats => {
            let db = LibraryDb::open(&db_path)?;
            let s = db.stats()?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&s)?);
                return Ok(());
            }
            let gb = s.total_size_bytes as f64 / 1_073_741_824.0;
            println!("Ainsuca — Estadísticas ({})", db_path.display());
            println!("  Pistas:              {}", s.total_tracks);
            println!("  Artistas únicos:     {}", s.total_artists);
            println!("  Álbumes únicos:      {}", s.total_albums);
            println!("  Duración total:      {}", format_ms(s.total_duration_ms));
            println!("  Tamaño total:        {gb:.2} GiB");
            println!("  Con Moodbar (.mood): {}", s.with_moodbar);
            println!("  Portada embebida:    {}", s.with_embedded_cover);
            println!("  Portada en carpeta:  {}", s.with_external_cover);
            println!("  Con ReplayGain:      {}", s.with_replaygain);
            println!("  Formatos:");
            for f in &s.formats {
                println!("    - {:6} {}", f.format, f.count);
            }
        }
        Commands::Search { query, limit } => {
            let db = LibraryDb::open(&db_path)?;
            let results = db.search(&query, limit)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&results)?);
                return Ok(());
            }
            if results.is_empty() {
                println!("Sin resultados para \"{query}\".");
                return Ok(());
            }
            for t in results {
                let mood_flag = if t.mood_path.is_some() { "[mood]" } else { "      " };
                println!(
                    "{mood_flag} {:>5} | [id={}] {} — {} ({}) [{}]",
                    format_ms(t.duration_ms),
                    t.id,
                    t.artist,
                    t.title,
                    t.album,
                    t.format
                );
            }
        }
        Commands::Albums { query, limit } => {
            let db = LibraryDb::open(&db_path)?;
            let mut list = db.list_albums(query.as_deref())?;
            list.truncate(limit);
            if as_json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else {
                for a in list {
                    println!("• {} — {} ({} pistas, {})", a.artist, a.album, a.track_count, a.format);
                }
            }
        }
        Commands::Tracks {
            album,
            artist,
            limit,
        } => {
            let db = LibraryDb::open(&db_path)?;
            let mut list = if let Some(alb) = album {
                db.list_tracks_by_album(&alb, artist.as_deref().unwrap_or(""))?
            } else if let Some(art) = artist {
                db.list_tracks_by_artist(&art)?
            } else {
                db.list_tracks(None)?
            };
            list.truncate(limit);
            if as_json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else {
                for t in list {
                    println!("[id={}] {:>5} | {} — {} ({})", t.id, format_ms(t.duration_ms), t.artist, t.title, t.album);
                }
            }
        }
        Commands::Artists { limit } => {
            let db = LibraryDb::open(&db_path)?;
            let rows = db.list_artists(limit)?;
            if as_json {
                let out: Vec<Value> = rows
                    .into_iter()
                    .map(|(artist, count)| json!({ "artist": artist, "track_count": count }))
                    .collect();
                println!("{}", serde_json::to_string_pretty(&out)?);
                return Ok(());
            }
            for (artist, count) in rows {
                println!("{count:>4}  {artist}");
            }
        }
        Commands::Duplicates { limit } => {
            let db = LibraryDb::open(&db_path)?;
            let report = find_duplicates(db.list_tracks(None)?);
            if as_json {
                println!("{}", serde_json::to_string_pretty(&report)?);
                return Ok(());
            }
            let mb = report.total_reclaimable_bytes as f64 / 1_048_576.0;
            println!(
                "Ainsuca — Duplicados detectados (solo lectura): {} grupos, {} archivos redundantes, {:.1} MiB recuperables",
                report.duplicate_group_count, report.redundant_file_count, mb
            );
            for (i, g) in report.groups.iter().take(limit).enumerate() {
                println!(
                    "\n{}. {} — {} ({:.1} MiB recuperables)",
                    i + 1,
                    g.artist,
                    g.title,
                    g.reclaimable_bytes as f64 / 1_048_576.0
                );
                for t in &g.tracks {
                    let tag = if t.path == g.recommended_keep_path {
                        "[CONSERVAR]"
                    } else {
                        "[REDUND.  ]"
                    };
                    let br = t
                        .bitrate_kbps
                        .map(|b| format!("{b}kbps"))
                        .unwrap_or_else(|| "?kbps".into());
                    let mood = if t.mood_path.is_some() { " +mood" } else { "" };
                    println!(
                        "   {tag} {} | {} {} | {:.1} MiB{mood} | {}",
                        t.format,
                        br,
                        format_ms(t.duration_ms),
                        t.file_size as f64 / 1_048_576.0,
                        t.path
                    );
                }
            }
            if report.groups.len() > limit {
                println!(
                    "\n… y {} grupos más (usa --limit N o --json).",
                    report.groups.len() - limit
                );
            }
        }
        Commands::Replaygain { all, limit, jobs } => {
            let mut db = LibraryDb::open(&db_path)?;
            run_batch_replaygain(&mut db, all, limit, jobs)?;
        }
        Commands::Mood { target, width } => {
            let target_path = Path::new(&target);
                let (label, mood_path) = if target_path.is_file() {
                (target.clone(), target_path.to_path_buf())
            } else {
                let db = LibraryDb::open(&db_path)?;
                let results = db.search(&target, 5)?;
                let (track, mp) = results
                    .into_iter()
                    .find_map(|t| t.mood_path.clone().map(|m| (t, PathBuf::from(m))))
                    .with_context(|| format!("no se encontró pista con .mood para \"{target}\""))?;
                (format!("{} — {}", track.artist, track.title), mp)
            };

            let width = width.max(1);
            let mood = Moodbar::from_path(&mood_path)?;
            if as_json {
                let compact = mood.downsample(width);
                println!("{}", serde_json::to_string(&compact)?);
            } else {
                println!("Moodbar: {label}");
                println!("Archivo: {}", mood_path.display());
                println!("Muestras: {} RGB ({} columnas)", mood.samples.len(), width);
                println!("{}", mood.render_ansi(width));
            }
        }
        Commands::Loudness { file } => {
            let start = Instant::now();
            let report = measure_file_loudness(&file)?;
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "file": file.to_string_lossy(),
                        "duration_ms": report.duration_ms,
                        "integrated_lufs": report.integrated_lufs,
                        "loudness_range_lu": report.loudness_range_lu,
                        "true_peak_dbtp": report.true_peak_dbtp,
                        "replaygain_gain_db": report.replaygain_gain_db,
                        "elapsed_ms": start.elapsed().as_millis(),
                    }))?
                );
                return Ok(());
            }
            println!("Ainsuca — EBU R128 ({} ms)", start.elapsed().as_millis());
            println!("  Archivo:             {}", file.display());
            println!("  Duración medida:     {}", format_ms(report.duration_ms));
            println!("  Sonoridad integrada: {:.2} LUFS", report.integrated_lufs);
            println!("  Rango dinámico (LRA):{:.2} LU", report.loudness_range_lu);
            println!("  True Peak:           {:.2} dBTP", report.true_peak_dbtp);
            println!(
                "  ReplayGain 2.0:      {:+.2} dB (ref -18.0 LUFS)",
                report.replaygain_gain_db
            );
        }
        Commands::Play {
            files,
            volume,
            seek_secs,
            duration_secs,
            eq,
            shuffle,
            replaygain,
        } => {
            if files.is_empty() {
                anyhow::bail!("indica al menos un archivo de audio");
            }
            let mut queue = PlayQueue::new(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(1),
            );
            queue.extend(files);
            if shuffle {
                queue.set_shuffle(true);
            }
            let ordered: Vec<PathBuf> = queue.ordered_items().into_iter().cloned().collect();

            let db_opt = if replaygain {
                match LibraryDb::open(&db_path) {
                    Ok(db) => Some(db),
                    Err(e) => {
                        eprintln!("Advertencia: no se pudo abrir DB para ReplayGain ({e})");
                        None
                    }
                }
            } else {
                None
            };

            let resolve_item = |path: PathBuf| -> PlayItem {
                if let Some(db) = db_opt.as_ref() {
                    let key_path = path.canonicalize().unwrap_or_else(|_| path.clone());
                    if let Ok(Some(t)) = db.get_track_by_path(&key_path.to_string_lossy()) {
                        return PlayItem {
                            path: key_path,
                            rg_gain_db: t.rg_track_gain_db,
                            rg_peak: t.rg_track_peak,
                            is_live: false,
                            referer: None,
                            user_agent: None,
                            duration_hint_ms: Some(t.duration_ms),
                        };
                    }
                }
                PlayItem::from_path(path)
            };

            let engine = EngineHandle::spawn_pipewire();
            engine.send(EngineCommand::SetVolume(volume))?;
            engine.send(EngineCommand::SetReplayGainEnabled(replaygain))?;
            if let Some(eq_raw) = eq {
                engine.send(EngineCommand::SetEqGains(parse_eq(&eq_raw)?))?;
            }

            let mut cli_items: Vec<PlayItem> = ordered.into_iter().map(resolve_item).collect();
            let mut next_idx = 0usize;
            if let Some(first) = cli_items.first().cloned() {
                next_idx = 1;
                engine.send(EngineCommand::PlayNow(first))?;
                if let Some(second) = cli_items.get(next_idx).cloned() {
                    engine.send(EngineCommand::SetUpcoming(Some(second)))?;
                }
            }

            if let Some(s) = seek_secs {
                let wait_start = Instant::now();
                while wait_start.elapsed() < Duration::from_secs(2) {
                    let st = engine.snapshot();
                    if st.state == PlaybackState::Playing || st.last_error.is_some() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(25));
                }
                engine.send(EngineCommand::SeekMs(s * 1000))?;
            }

            let started = Instant::now();
            let mut last_path: Option<PathBuf> = None;
            let mut last_transitions = 0u64;
            let mut had_error: Option<String> = None;
            loop {
                thread::sleep(Duration::from_millis(200));
                let snap = engine.snapshot();
                if snap.auto_transitions > last_transitions {
                    let delta = (snap.auto_transitions - last_transitions) as usize;
                    last_transitions = snap.auto_transitions;
                    next_idx = next_idx.saturating_add(delta);
                    let upcoming = cli_items.get(next_idx).cloned();
                    let _ = engine.send(EngineCommand::SetUpcoming(upcoming));
                }
                if snap.current_path != last_path {
                    if let Some(p) = &snap.current_path {
                        let rg_info = snap
                            .applied_rg_db
                            .map(|g| format!(", RG {g:+.2} dB"))
                            .unwrap_or_default();
                        println!(
                            "▶ Reproduciendo: {} ({} Hz, {} ch, dur {}{rg_info})",
                            p.display(),
                            snap.sample_rate,
                            snap.channels,
                            snap.duration_ms
                                .map(format_ms)
                                .unwrap_or_else(|| "?".into())
                        );
                    }
                    last_path = snap.current_path.clone();
                }
                if let Some(err) = snap.last_error.clone() {
                    had_error = Some(err);
                }
                if snap.state == PlaybackState::Stopped
                    && (had_error.is_some() || started.elapsed() > Duration::from_millis(500))
                {
                    break;
                }
                if let Some(limit) = duration_secs
                    && started.elapsed() >= Duration::from_secs(limit)
                {
                    println!("⏹ Límite de prueba alcanzado ({limit}s).");
                    break;
                }
            }
            cli_items.clear();
            engine.join();
            if let Some(err) = had_error {
                anyhow::bail!("error de reproducción: {err}");
            }
        }
        Commands::Tui => {
            let db = LibraryDb::open(&db_path)?;
            tui::run_tui(db)?;
        }
        Commands::Status => {
            print_val(&ipc_call(&socket, "status", json!({}))?, as_json)?;
        }
        Commands::Toggle => {
            print_val(&ipc_call(&socket, "toggle", json!({}))?, as_json)?;
        }
        Commands::Resume => {
            print_val(&ipc_call(&socket, "play", json!({}))?, as_json)?;
        }
        Commands::Pause => {
            print_val(&ipc_call(&socket, "pause", json!({}))?, as_json)?;
        }
        Commands::Stop => {
            print_val(&ipc_call(&socket, "stop", json!({}))?, as_json)?;
        }
        Commands::Next => {
            print_val(&ipc_call(&socket, "next", json!({}))?, as_json)?;
        }
        Commands::Prev => {
            print_val(&ipc_call(&socket, "prev", json!({}))?, as_json)?;
        }
        Commands::Seek { target } => {
            print_val(&ipc_call(&socket, "seek", parse_seek_arg(&target)?)?, as_json)?;
        }
        Commands::Volume { value } => {
            print_val(&ipc_call(&socket, "volume", json!({ "value": value }))?, as_json)?;
        }
        Commands::Mute { state } => {
            let args = match parse_toggle_arg(state.as_deref()) {
                Some(b) => json!({ "state": b }),
                None => json!({}),
            };
            print_val(&ipc_call(&socket, "mute", args)?, as_json)?;
        }
        Commands::Shuffle { state } => {
            let args = match parse_toggle_arg(state.as_deref()) {
                Some(b) => json!({ "state": b }),
                None => json!({}),
            };
            print_val(&ipc_call(&socket, "shuffle", args)?, as_json)?;
        }
        Commands::Repeat { mode } => {
            print_val(&ipc_call(&socket, "repeat", json!({ "mode": mode }))?, as_json)?;
        }
        Commands::Eq { value } => {
            let args = if value.contains(',') {
                let gains = parse_eq(&value)?;
                json!({ "gains": gains })
            } else {
                json!({ "preset": value })
            };
            print_val(&ipc_call(&socket, "eq", args)?, as_json)?;
        }
        Commands::Preamp { db } => {
            print_val(&ipc_call(&socket, "preamp", json!({ "db": db }))?, as_json)?;
        }
        Commands::Rg { state } => {
            let args = match parse_toggle_arg(state.as_deref()) {
                Some(b) => json!({ "enabled": b }),
                None => json!({}),
            };
            print_val(&ipc_call(&socket, "replaygain", args)?, as_json)?;
        }
        Commands::Open { page } => {
            print_val(&ipc_call(&socket, "navigate", json!({ "page": page }))?, as_json)?;
        }
        Commands::Raise => {
            print_val(&ipc_call(&socket, "raise", json!({}))?, as_json)?;
        }
        Commands::Quit => {
            print_val(&ipc_call(&socket, "quit", json!({}))?, as_json)?;
        }
        Commands::Notify { msg } => {
            print_val(&ipc_call(&socket, "toast", json!({ "msg": msg }))?, as_json)?;
        }
        Commands::PlayTrack { target } => {
            let args = if let Ok(id) = target.parse::<i64>() {
                json!({ "track_id": id })
            } else if Path::new(&target).exists() {
                json!({ "path": target })
            } else {
                json!({ "query": target })
            };
            print_val(&ipc_call(&socket, "play_track", args)?, as_json)?;
        }
        Commands::PlayAlbum { album, artist } => {
            print_val(
                &ipc_call(&socket, "play_album", json!({ "album": album, "artist": artist }))?,
                as_json,
            )?;
        }
        Commands::PlayArtist { artist } => {
            print_val(&ipc_call(&socket, "play_artist", json!({ "artist": artist }))?, as_json)?;
        }
        Commands::Ipc { cmd, args } => {
            let parsed: Value = serde_json::from_str(&args).context("args JSON inválido")?;
            print_val(&ipc_call(&socket, &cmd, parsed)?, as_json)?;
        }
        Commands::Folders { sub } => handle_folders(&db_path, sub, as_json)?,
        Commands::Queue { sub } => handle_queue(&socket, sub, as_json)?,
        Commands::Playlist { sub } => handle_playlist(&db_path, &socket, sub, as_json)?,
        Commands::Radio { sub } => handle_radio(&socket, sub, as_json)?,
        Commands::Stream { sub } => handle_stream(&db_path, &socket, sub, as_json)?,
        Commands::Lyrics { sub } => handle_lyrics(&db_path, &socket, sub, as_json)?,
        Commands::Info { artist, album } => handle_info(&artist, &album, as_json)?,
        Commands::Discover { seeds } => handle_discover(&seeds, as_json)?,
        Commands::Like { artist, title } => handle_react(&db_path, &socket, "like", artist, title, as_json)?,
        Commands::Dislike { artist, title } => handle_react(&db_path, &socket, "dislike", artist, title, as_json)?,
        Commands::Fav { artist, title } => handle_react(&db_path, &socket, "favorite", artist, title, as_json)?,
        Commands::Unreact { artist, title } => handle_react(&db_path, &socket, "neutral", artist, title, as_json)?,
        Commands::Taste { sub } => handle_taste(&db_path, sub, as_json)?,
        Commands::Catalog { sub } => handle_catalog(sub, as_json)?,
        Commands::Plugins { sub } => handle_plugins(sub, as_json)?,
        Commands::Yt { sub } => handle_yt(sub, as_json)?,
        Commands::Resolve { artist, title, duration_ms } => handle_resolve(&artist, &title, duration_ms, as_json)?,
        Commands::Update { sub } => handle_update(sub, as_json)?,
        Commands::Enrich { target, overwrite } => handle_enrich(&db_path, &target, overwrite, as_json)?,
        Commands::Ui { sub } => handle_ui(&socket, sub, as_json)?,
        Commands::Doctor => handle_doctor(&db_path, &socket, as_json)?,
        Commands::Mcp => run_mcp_server(&socket)?,
    }

    Ok(())
}
