mod tui;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ainsuca_audio::{
    EQ_BAND_COUNT, EngineCommand, EngineHandle, PlayItem, PlaybackState, measure_file_loudness,
};
use ainsuca_library::{LibraryDb, Moodbar, find_duplicates, scan_directory};
use ainsuca_queue::PlayQueue;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "ainsuca",
    version,
    about = "Ainsuca — Reproductor de música local en Rust puro"
)]
struct Cli {
    /// Ruta a la base de datos SQLite de la biblioteca.
    #[arg(long, global = true)]
    db: Option<PathBuf>,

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
    /// Lista los artistas con más pistas.
    Artists {
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
    /// Detecta pistas duplicadas (solo lectura; nunca borra archivos).
    Duplicates {
        #[arg(long)]
        json: bool,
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
        #[arg(long)]
        json: bool,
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
}

fn default_db_path() -> PathBuf {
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
    let cli = Cli::parse();
    let db_path = cli.db.unwrap_or_else(default_db_path);

    match cli.command {
        Commands::Scan { dir, prune } => {
            let mut db = LibraryDb::open(&db_path)?;
            let report = scan_directory(&mut db, &dir, prune)?;
            let stats = db.stats()?;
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
            if results.is_empty() {
                println!("Sin resultados para \"{query}\".");
                return Ok(());
            }
            for t in results {
                let mood_flag = if t.mood_path.is_some() { "[mood]" } else { "      " };
                println!(
                    "{mood_flag} {:>5} | {} — {} ({}) [{}]",
                    format_ms(t.duration_ms),
                    t.artist,
                    t.title,
                    t.album,
                    t.format
                );
            }
        }
        Commands::Artists { limit } => {
            let db = LibraryDb::open(&db_path)?;
            for (artist, count) in db.list_artists(limit)? {
                println!("{count:>4}  {artist}");
            }
        }
        Commands::Duplicates { json, limit } => {
            let db = LibraryDb::open(&db_path)?;
            let report = find_duplicates(db.list_tracks(None)?);
            if json {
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
        Commands::Mood {
            target,
            width,
            json,
        } => {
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
            if json {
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
    }

    Ok(())
}
