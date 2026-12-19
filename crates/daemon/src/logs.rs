//! Bounded diagnostics. Retain only the static message and numeric batch counts.
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
use tracing::{
    field::{Field, Visit},
    Event, Subscriber,
};
use tracing_subscriber::{layer::Context, prelude::*, Layer};
const LIMIT: u64 = 2 * 1024 * 1024;
struct Log {
    dir: PathBuf,
    last: Mutex<HashMap<&'static str, Instant>>,
    debug: bool,
}
#[derive(Default)]
struct Message {
    body: String,
    count: Option<u64>,
}
impl Visit for Message {
    fn record_debug(&mut self, f: &Field, v: &dyn std::fmt::Debug) {
        if f.name() == "message" {
            self.body = format!("{v:?}")
        }
    }
    fn record_u64(&mut self, f: &Field, v: u64) {
        if matches!(f.name(), "pending" | "unwritten") {
            self.count = Some(v)
        }
    }
}
impl Log {
    fn write(&self, line: &str) -> std::io::Result<()> {
        let path = self.dir.join("screentime.log");
        if fs::metadata(&path).is_ok_and(|m| m.len() + line.len() as u64 > LIMIT) {
            for i in (1..=4).rev() {
                let old = if i == 1 {
                    path.clone()
                } else {
                    self.dir.join(format!("screentime.{}.log", i - 1))
                };
                if old.exists() {
                    fs::rename(old, self.dir.join(format!("screentime.{i}.log")))?;
                }
            }
        }
        fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)?
            .write_all(line.as_bytes())
    }
}
impl<S: Subscriber> Layer<S> for Log {
    fn enabled(&self, meta: &tracing::Metadata<'_>, _: Context<'_, S>) -> bool {
        meta.target().starts_with("screentime_")
            && (*meta.level() <= tracing::Level::INFO || self.debug)
    }
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let Ok(mut last) = self.last.lock() else {
            return;
        };
        let meta = event.metadata();
        if *meta.level() == tracing::Level::WARN {
            if last
                .get(meta.name())
                .is_some_and(|t| t.elapsed() < Duration::from_secs(60))
            {
                return;
            }
            last.insert(meta.name(), Instant::now());
        }
        let mut msg = Message::default();
        event.record(&mut msg);
        let count = msg.count.map(|n| format!(" rows={n}")).unwrap_or_default();
        let line = format!(
            "{} {} {}{}\n",
            chrono::Utc::now().to_rfc3339(),
            meta.level(),
            msg.body,
            count
        );
        if self.write(&line).is_err() {
            eprintln!("Screentime log write failed")
        }
    }
}
pub(crate) fn install(db: &Path, debug: bool) -> anyhow::Result<()> {
    let dir = db
        .parent()
        .ok_or_else(|| anyhow::anyhow!("missing log folder"))?
        .join("logs");
    fs::create_dir_all(&dir)?;
    let log = Log {
        dir,
        last: Mutex::new(HashMap::new()),
        debug,
    };
    log.write("")?;
    tracing_subscriber::registry().with(log).try_init()?;
    std::panic::set_hook(Box::new(|_| tracing::error!("worker panic")));
    Ok(())
}
