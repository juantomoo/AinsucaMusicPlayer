use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use ainsuca_audio::{
    EQ_BAND_COUNT, EngineCommand, EngineHandle, PlaybackState, measure_file_loudness,
};
use ainsuca_library::{LibraryDb, Moodbar, scan_directory};
use ainsuca_queue::PlayQueue;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "ainsuca",
    version,
    about = "Ainsuca — Reproductor de música local en Rust (CLI Fase 0)"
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
    },
}

fn default_db_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("ainsuca").join("library.db");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".local/share/ainsuca/library.db");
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
    arr.copy_from_slice(&parts);
    Ok(arr)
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
            println!("  Con ReplayGain tag:  {}", s.with_replaygain);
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
                let track = results
                    .into_iter()
                    .find(|t| t.mood_path.is_some())
                    .with_context(|| format!("no se encontró pista con .mood para \"{target}\""))?;
                let mp = PathBuf::from(track.mood_path.as_ref().unwrap());
                (format!("{} — {}", track.artist, track.title), mp)
            };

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

            let engine = EngineHandle::spawn_pipewire();
            engine.send(EngineCommand::SetVolume(volume))?;
            if let Some(eq_raw) = eq {
                engine.send(EngineCommand::SetEqGains(parse_eq(&eq_raw)?))?;
            }
            engine.send(EngineCommand::Play(ordered))?;
            if let Some(s) = seek_secs {
                thread::sleep(Duration::from_millis(80));
                engine.send(EngineCommand::SeekMs(s * 1000))?;
            }

            let started = Instant::now();
            let mut last_path: Option<PathBuf> = None;
            loop {
                thread::sleep(Duration::from_millis(200));
                let snap = engine.snapshot();
                if snap.current_path != last_path {
                    if let Some(p) = &snap.current_path {
                        println!(
                            "▶ Reproduciendo: {} ({} Hz, {} ch, dur {})",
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
                if snap.state == PlaybackState::Stopped && started.elapsed() > Duration::from_millis(500) {
                    break;
                }
                if let Some(limit) = duration_secs
                    && started.elapsed() >= Duration::from_secs(limit)
                {
                    println!("⏹ Límite de prueba alcanzado ({limit}s).");
                    break;
                }
            }
            engine.join();
        }
    }

    Ok(())
}
