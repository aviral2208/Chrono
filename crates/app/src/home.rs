//! Local Home arrangement and shared summaries for the current database revision.
use crate::{
    generated::{HomeSlot, Report},
    overview::{self, Request, Snapshot},
};
use anyhow::{ensure, Result};
use screentime_storage::Reader;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Module {
    Screen,
    Average,
    Leader,
    Battery,
    Chart,
    Apps,
    Resources,
    Highlights,
}

const GALLERY: [Module; 8] = [
    Module::Screen,
    Module::Average,
    Module::Leader,
    Module::Battery,
    Module::Chart,
    Module::Apps,
    Module::Resources,
    Module::Highlights,
];

impl Module {
    fn minimum(self) -> i32 {
        if self as i32 >= Module::Chart as i32 {
            2
        } else {
            1
        }
    }
    fn height(self) -> i32 {
        match self {
            Self::Chart | Self::Apps => 48,
            Self::Resources | Self::Highlights => 26,
            _ => 21,
        }
    }
    fn pin(self) -> Pin {
        Pin {
            module: self,
            width: if self == Self::Screen {
                2
            } else {
                self.minimum()
            },
            period: match self {
                Self::Average | Self::Highlights => 2,
                _ => 1,
            },
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Pin {
    module: Module,
    width: i32,
    period: usize,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    version: u8,
    pins: Vec<Pin>,
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            version: 1,
            pins: [
                Module::Screen,
                Module::Average,
                Module::Leader,
                Module::Chart,
                Module::Apps,
            ]
            .map(Module::pin)
            .to_vec(),
        }
    }
}
impl Layout {
    fn validate(&self) -> Result<()> {
        ensure!(self.version == 1, "Unsupported Home layout version");
        let mut seen = HashSet::new();
        for pin in &self.pins {
            ensure!(
                seen.insert(pin.module)
                    && (1..=4).contains(&pin.period)
                    && [1, 2, 4].contains(&pin.width)
                    && pin.width >= pin.module.minimum(),
                "Invalid Home layout"
            );
        }
        Ok(())
    }
    fn slots(&self) -> Vec<HomeSlot> {
        let mut slots = Vec::new();
        let (mut x, mut y, mut height) = (0, 0, 0);
        for pin in &self.pins {
            let h = pin.module.height();
            if x + pin.width > 4 || height != h {
                y += height;
                x = 0;
                height = h;
            }
            slots.push(HomeSlot {
                kind: pin.module as i32,
                col: x,
                top: y,
                span: pin.width,
                units: h,
                period: pin.period as i32,
            });
            x += pin.width;
        }
        slots
    }
    fn edit(&mut self, edit: Edit) {
        let pins = &mut self.pins;
        match edit {
            Edit::Reset => *self = Self::default(),
            Edit::Toggle(kind) => {
                if let Some(&module) = GALLERY.get(kind) {
                    if let Some(index) = pins.iter().position(|p| p.module == module) {
                        pins.remove(index);
                    } else {
                        pins.push(module.pin());
                    }
                }
            }
            Edit::Move(from, to) if from < pins.len() && to < pins.len() => {
                let pin = pins.remove(from);
                pins.insert(to, pin);
            }
            Edit::Period(index, period) if index < pins.len() => pins[index].period = period,
            Edit::Resize(index, width) if index < pins.len() => pins[index].width = width,
            _ => {}
        }
    }
}

pub(crate) enum Edit {
    Load,
    Toggle(usize),
    Move(usize, usize),
    Period(usize, usize),
    Resize(usize, i32),
    Reset,
}
pub(crate) struct Home {
    file: PathBuf,
    layout: Layout,
    loaded: bool,
    read_only: bool,
    cached: HashSet<usize>,
}
pub(crate) struct Update {
    slots: Vec<HomeSlot>,
    reports: Vec<(usize, overview::Dashboard)>,
    warning: bool,
}
impl Home {
    pub fn new(db: &Path) -> Self {
        // Explicit preview databases have their own preference file next to the fixture.
        Self {
            file: {
                let mut file = db.as_os_str().to_owned();
                file.push(".home.toml");
                file.into()
            },
            layout: Layout::default(),
            loaded: false,
            read_only: false,
            cached: HashSet::new(),
        }
    }
    fn read(&self) -> Result<Layout> {
        let data = match fs::read_to_string(&self.file) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Layout::default()),
            Err(e) => return Err(e.into()),
        };
        let layout: Layout = toml::from_str(&data)?;
        layout.validate()?;
        Ok(layout)
    }
    fn save(&self) -> Result<()> {
        use std::io::Write;
        let data = toml::to_string_pretty(&self.layout)?;
        let tmp = self
            .file
            .with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        let result = (|| -> Result<()> {
            file.write_all(data.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, &self.file)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
    pub fn invalidate(&mut self) {
        self.cached.clear();
    }

    pub fn apply(&mut self, db: &Reader, mut q: Request, edit: Edit) -> Result<Update> {
        if !self.loaded {
            match self.read() {
                Ok(layout) => self.layout = layout,
                Err(_) => self.read_only = true,
            }
            self.loaded = true;
        }
        let mut warning = self.read_only;
        if !matches!(edit, Edit::Load) {
            self.layout.edit(edit);
            self.layout.validate()?;
            if !self.read_only && self.save().is_err() {
                warning = true;
            }
        }
        let mut reports = Vec::new();
        for period in std::iter::once(1).chain(self.layout.pins.iter().map(|pin| pin.period)) {
            if self.cached.contains(&period) || reports.iter().any(|(p, _)| *p == period) {
                continue;
            }
            q.period = period;
            q.at = q.today;
            q.mask = 1;
            let result = overview::load(db, q, &mut Snapshot::default())?;
            reports.push((period, result));
        }
        self.cached
            .extend(reports.iter().map(|(period, _)| *period));
        Ok(Update {
            slots: self.layout.slots(),
            reports,
            warning,
        })
    }
}
pub(crate) fn present(ui: &crate::generated::OverviewWindow, data: Update) {
    use slint::Model;
    let model = ui.get_reports();
    for (period, dashboard) in data.reports {
        if period == 1 {
            ui.set_today_stats(dashboard.summary.clone());
        }
        let labels: Vec<slint::SharedString> =
            dashboard.ticks.into_iter().map(Into::into).collect();
        let apps: Vec<_> = dashboard.apps.into_iter().map(crate::app_row).collect();
        model.set_row_data(
            period,
            Report {
                summary: dashboard.summary,
                apps: apps.as_slice().into(),
                bars: dashboard.bars.as_slice().into(),
                ticks: labels.as_slice().into(),
            },
        );
    }
    let mut pinned = [false; 8];
    for slot in &data.slots {
        pinned[slot.kind as usize] = true;
    }
    crate::patch(ui.get_pinned(), &pinned, |m| ui.set_pinned(m));
    crate::patch(ui.get_slots(), &data.slots, |m| ui.set_slots(m));
    ui.set_home_warning(data.warning);
}
