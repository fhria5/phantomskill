//! Progress UI `phantomskill sync` (spec v0.2.0 §2.3).
//!
//! Tiga mode efektif, dipilih otomatis dari flag `--progress`,
//! `--json`, `--quiet`, TTY stderr, `NO_COLOR`, dan `TERM=dumb`:
//! baris status TTY yang diperbarui di tempat, baris log berkala
//! non-TTY, atau event JSON-lines. Semua progress ke **stderr**;
//! stdout tidak pernah disentuh (kontrak `--json` agen utuh).
//!
//! Hitungan approved/quarantined selama berjalan adalah hitungan job
//! selesai sejauh ini; angka final tetap ringkasan sesudah penulisan
//! DB (termasuk cache hit dan skill oversized/symlink-escape yang
//! tidak masuk antrean scan).
use clap::ValueEnum;
use std::io::Write;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Pilihan `--progress` dari pengguna.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Default)]
pub enum ProgressChoice {
    #[default]
    Auto,
    Tty,
    Log,
    Json,
    Off,
}

/// Mode yang benar-benar dipakai sesudah resolusi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressMode {
    Tty,
    Log,
    Json,
    Off,
}

/// Resolusi mode. Presedensi: `--quiet` > `--progress` eksplisit >
/// `--json` > TTY stderr. `NO_COLOR`/`TERM=dumb` menurunkan mode TTY
/// otomatis ke log; `--progress tty` eksplisit tetap memaksa TTY.
pub fn resolve_mode(
    choice: ProgressChoice,
    json: bool,
    quiet: bool,
    stderr_is_tty: bool,
    no_color: bool,
    term_dumb: bool,
) -> ProgressMode {
    if quiet {
        return ProgressMode::Off;
    }
    match choice {
        ProgressChoice::Off => ProgressMode::Off,
        ProgressChoice::Tty => ProgressMode::Tty,
        ProgressChoice::Log => ProgressMode::Log,
        ProgressChoice::Json => ProgressMode::Json,
        ProgressChoice::Auto => {
            if json {
                ProgressMode::Json
            } else if stderr_is_tty && !no_color && !term_dumb {
                ProgressMode::Tty
            } else {
                ProgressMode::Log
            }
        }
    }
}

/// ETA detik dari median 5 durasi job terakhir. `None` sebelum 3 job
/// selesai (estimasi belum layak ditampilkan). Sisa job dibagi worker
/// karena job berjalan paralel; satu skill 300 detik tidak merusak
/// median seperti mean.
pub fn eta_secs(durations: &[Duration], remaining: usize, workers: usize) -> Option<u64> {
    if durations.len() < 3 || remaining == 0 {
        return None;
    }
    let mut recent: Vec<f64> = durations
        .iter()
        .rev()
        .take(5)
        .map(|d| d.as_secs_f64())
        .collect();
    recent.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = recent[recent.len() / 2];
    let workers = workers.max(1) as f64;
    Some((median * remaining as f64 / workers).ceil() as u64)
}

/// Format durasi ringkas Indonesia: `45d`, `2m10d`, `1j05m`.
pub fn fmt_duration(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m{:02}s", secs / 60, secs % 60)
    } else {
        format!("{}h{:02}m", secs / 3600, (secs % 3600) / 60)
    }
}

#[derive(Default)]
struct State {
    done: usize,
    approved: usize,
    quarantined: usize,
    durations: Vec<Duration>,
    last_log_at: Option<Instant>,
    last_log_bucket: usize,
}

/// Pelapor progress satu repo. Aman dipanggil dari banyak worker.
pub struct Progress {
    mode: ProgressMode,
    repo: String,
    total: usize,
    cached: usize,
    workers: usize,
    state: Mutex<State>,
}

impl Progress {
    pub fn new(
        mode: ProgressMode,
        repo: &str,
        total: usize,
        cached: usize,
        workers: usize,
    ) -> Self {
        Self {
            mode,
            repo: repo.to_string(),
            total,
            cached,
            workers: workers.max(1),
            state: Mutex::new(State::default()),
        }
    }

    fn eta(&self, st: &State) -> Option<u64> {
        eta_secs(
            &st.durations,
            self.total.saturating_sub(st.done),
            self.workers,
        )
    }

    /// Baris status TTY (tanpa `\r`/hapus baris; itu urusan penulis).
    fn tty_line(&self, st: &State) -> String {
        let eta = match self.eta(st) {
            Some(s) => format!("±{} left", fmt_duration(s)),
            None if st.done >= self.total => "done".to_string(),
            None => "estimating…".to_string(),
        };
        format!(
            "{}: scanning {}/{} · approved {} · quarantined {} · cached {} · {} ({} workers)",
            self.repo,
            st.done,
            self.total,
            st.approved,
            st.quarantined,
            self.cached,
            eta,
            self.workers
        )
    }

    fn log_line(&self, st: &State) -> String {
        let eta = self
            .eta(st)
            .map(|s| s.to_string())
            .unwrap_or_else(|| "-".into());
        format!(
            "sync repo={} done={} total={} approved={} quarantined={} cached={} eta_secs={}",
            self.repo, st.done, self.total, st.approved, st.quarantined, self.cached, eta
        )
    }

    fn json_event(&self, st: &State) -> String {
        serde_json::json!({
            "event": "sync_progress",
            "repo": self.repo,
            "done": st.done,
            "total": self.total,
            "approved": st.approved,
            "quarantined": st.quarantined,
            "cached": self.cached,
            "workers": self.workers,
            "eta_secs": self.eta(st),
        })
        .to_string()
    }

    /// Satu job selesai. `approved` = verdict lolos gerbang sejauh ini.
    pub fn job_done(&self, approved: bool, duration: Duration) {
        if self.mode == ProgressMode::Off {
            return;
        }
        let mut st = self.state.lock().unwrap();
        st.done += 1;
        if approved {
            st.approved += 1;
        } else {
            st.quarantined += 1;
        }
        st.durations.push(duration);
        let mut err = std::io::stderr().lock();
        match self.mode {
            ProgressMode::Off => {}
            ProgressMode::Tty => {
                let _ = write!(err, "\r\x1b[2K{}", self.tty_line(&st));
                let _ = err.flush();
            }
            ProgressMode::Json => {
                let _ = writeln!(err, "{}", self.json_event(&st));
            }
            ProgressMode::Log => {
                // Maks 1 baris per 5 detik atau per 10% kemajuan.
                let bucket = (st.done * 10).checked_div(self.total).unwrap_or(10);
                let due_time = st
                    .last_log_at
                    .map(|t| t.elapsed() >= Duration::from_secs(5))
                    .unwrap_or(true);
                if due_time || bucket > st.last_log_bucket || st.done >= self.total {
                    let _ = writeln!(err, "{}", self.log_line(&st));
                    st.last_log_at = Some(Instant::now());
                    st.last_log_bucket = bucket;
                }
            }
        }
    }

    /// Ringkasan permanen per repo sesudah penulisan DB. Angka final
    /// dari pemanggil, bukan hitungan berjalan.
    #[allow(clippy::too_many_arguments)]
    pub fn repo_done(
        &self,
        commit: &str,
        skills: usize,
        approved: usize,
        quarantined: usize,
        scanned: usize,
        cached: usize,
        duration_secs: u64,
    ) {
        match self.mode {
            ProgressMode::Off => {}
            ProgressMode::Json => {
                let event = serde_json::json!({
                    "event": "sync_repo_done",
                    "repo": self.repo,
                    "commit": commit,
                    "skills": skills,
                    "approved": approved,
                    "quarantined": quarantined,
                    "scanned": scanned,
                    "cached": cached,
                    "workers": self.workers,
                    "duration_secs": duration_secs,
                });
                eprintln!("{event}");
            }
            ProgressMode::Tty => {
                // Hanya bersihkan baris status: ringkasan permanen dicetak
                // sekali oleh pemanggil (stdout), bukan dua kali.
                let _ = (
                    commit,
                    skills,
                    approved,
                    quarantined,
                    scanned,
                    cached,
                    duration_secs,
                );
                eprint!("\r\x1b[2K");
                let _ = std::io::stderr().flush();
            }
            ProgressMode::Log => {
                let _ = (
                    commit,
                    skills,
                    approved,
                    quarantined,
                    scanned,
                    cached,
                    duration_secs,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_selection_matrix() {
        use ProgressChoice as C;
        use ProgressMode as M;
        // Auto: TTY manusia -> tty; pipa/CI -> log; --json -> json.
        assert_eq!(
            resolve_mode(C::Auto, false, false, true, false, false),
            M::Tty
        );
        assert_eq!(
            resolve_mode(C::Auto, false, false, false, false, false),
            M::Log
        );
        assert_eq!(
            resolve_mode(C::Auto, true, false, true, false, false),
            M::Json
        );
        assert_eq!(
            resolve_mode(C::Auto, true, false, false, false, false),
            M::Json
        );
        // NO_COLOR / TERM=dumb menurunkan TTY otomatis ke log.
        assert_eq!(
            resolve_mode(C::Auto, false, false, true, true, false),
            M::Log
        );
        assert_eq!(
            resolve_mode(C::Auto, false, false, true, false, true),
            M::Log
        );
        // Eksplisit memaksa, termasuk tty walau bukan TTY/NO_COLOR.
        assert_eq!(
            resolve_mode(C::Tty, false, false, false, true, true),
            M::Tty
        );
        assert_eq!(
            resolve_mode(C::Log, true, false, true, false, false),
            M::Log
        );
        assert_eq!(
            resolve_mode(C::Json, false, false, true, false, false),
            M::Json
        );
        assert_eq!(
            resolve_mode(C::Off, false, false, true, false, false),
            M::Off
        );
        // --quiet menang atas semuanya.
        assert_eq!(
            resolve_mode(C::Auto, false, true, true, false, false),
            M::Off
        );
        assert_eq!(
            resolve_mode(C::Json, true, true, false, false, false),
            M::Off
        );
    }

    #[test]
    fn eta_median_last_five() {
        let d = |s: u64| Duration::from_secs(s);
        // Sebelum 3 job selesai: belum ditampilkan.
        assert_eq!(eta_secs(&[d(10), d(10)], 5, 1), None);
        // Median, bukan mean: satu job 300 dtk tidak merusak estimasi.
        assert_eq!(eta_secs(&[d(10), d(12), d(300)], 4, 1), Some(48));
        // Hanya 5 terakhir yang dipakai.
        assert_eq!(
            eta_secs(&[d(100), d(100), d(10), d(10), d(10), d(10), d(10)], 2, 1),
            Some(20)
        );
        // Sisa dibagi worker paralel.
        assert_eq!(eta_secs(&[d(20), d(20), d(20)], 8, 4), Some(40));
        // Tidak ada sisa: tidak ada ETA.
        assert_eq!(eta_secs(&[d(20), d(20), d(20)], 0, 4), None);
    }

    #[test]
    fn duration_format() {
        assert_eq!(fmt_duration(45), "45s");
        assert_eq!(fmt_duration(130), "2m10s");
        assert_eq!(fmt_duration(3900), "1h05m");
    }

    #[test]
    fn json_event_shape() {
        let p = Progress::new(ProgressMode::Json, "anthropics-skills", 19, 0, 4);
        let st = State {
            done: 12,
            approved: 9,
            quarantined: 3,
            durations: vec![Duration::from_secs(20); 3],
            ..Default::default()
        };
        let v: serde_json::Value = serde_json::from_str(&p.json_event(&st)).unwrap();
        assert_eq!(v["event"], "sync_progress");
        assert_eq!(v["repo"], "anthropics-skills");
        assert_eq!(v["done"], 12);
        assert_eq!(v["total"], 19);
        assert_eq!(v["approved"], 9);
        assert_eq!(v["quarantined"], 3);
        assert_eq!(v["cached"], 0);
        assert_eq!(v["workers"], 4);
        // median 20 dtk * sisa 7 / 4 worker = 35
        assert_eq!(v["eta_secs"], 35);
        // Sebelum 3 job: eta_secs null, bukan 0.
        let st2 = State {
            done: 1,
            ..Default::default()
        };
        let v2: serde_json::Value = serde_json::from_str(&p.json_event(&st2)).unwrap();
        assert!(v2["eta_secs"].is_null());
    }

    #[test]
    fn tty_and_log_line_shape() {
        let p = Progress::new(ProgressMode::Tty, "anthropics-skills", 19, 2, 4);
        let st = State {
            done: 12,
            approved: 9,
            quarantined: 3,
            durations: vec![Duration::from_secs(20); 3],
            ..Default::default()
        };
        assert_eq!(
            p.tty_line(&st),
            "anthropics-skills: scanning 12/19 · approved 9 · quarantined 3 · cached 2 · ±35s left (4 workers)"
        );
        assert_eq!(
            p.log_line(&st),
            "sync repo=anthropics-skills done=12 total=19 approved=9 quarantined=3 cached=2 eta_secs=35"
        );
        // Awal: menghitung…
        let st0 = State::default();
        assert!(p.tty_line(&st0).contains("estimating…"));
    }
}
