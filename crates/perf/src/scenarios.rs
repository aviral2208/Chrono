use anyhow::{bail, Result};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Scenario {
    pub name: &'static str,
    pub windows: usize,
    pub processes: usize,
    pub ticks: u64,
}

impl Scenario {
    pub fn background(self) -> bool {
        matches!(self.name, "background" | "storage-heavy")
    }
    pub fn apps(self) -> usize {
        if self.name == "multi-pid" {
            5
        } else {
            self.processes
        }
    }
}

pub(crate) fn all() -> impl Iterator<Item = Scenario> {
    [
        ("idle", 20, 150),
        ("light", 5, 50),
        ("normal", 20, 150),
        ("tool-focus", 20, 150),
        ("heavy", 75, 400),
        ("background", 20, 300),
        ("occlusion", 150, 200),
        ("multi-pid", 30, 250),
        ("churn", 20, 150),
        ("long-running", 20, 150),
        ("storage-heavy", 50, 300),
    ]
    .into_iter()
    .map(|(name, windows, processes)| Scenario {
        name,
        windows,
        processes,
        ticks: if name == "long-running" { 86400 } else { 1800 },
    })
}

pub(crate) fn select(args: &[String]) -> Result<Vec<Scenario>> {
    match args {
        [cmd] if cmd == "baseline" => Ok(all().collect()),
        [cmd, name] if cmd == "scenario" => Ok(vec![all()
            .find(|s| s.name == name)
            .ok_or_else(|| anyhow::anyhow!("unknown scenario {name}"))?]),
        _ => bail!("usage: screentime-perf baseline | scenario <name>"),
    }
}
