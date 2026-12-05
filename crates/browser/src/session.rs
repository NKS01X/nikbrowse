use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::Path;

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Stream {
    pub orbit: String,
    pub lane: String,
}

impl Default for Stream {
    fn default() -> Self {
        Self {
            orbit: "personal".into(),
            lane: "now".into(),
        }
    }
}

impl Stream {
    pub fn update(&mut self, orbit: Option<&str>, lane: Option<&str>) {
        if let Some(orbit @ ("personal" | "work" | "research" | "reading")) = orbit {
            self.orbit = orbit.to_owned();
        }
        if let Some(lane @ ("now" | "next" | "parked")) = lane {
            self.lane = lane.to_owned();
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub stream: Stream,
}

#[derive(Default, Deserialize, Serialize)]
pub struct Session {
    pub active_index: usize,
    pub tabs: Vec<SavedTab>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub restore_session: bool,
    pub blocking: bool,
    pub memory_saver: bool,
    pub exceptions: BTreeSet<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            restore_session: true,
            blocking: true,
            memory_saver: false,
            exceptions: BTreeSet::new(),
        }
    }
}

pub fn read<T: for<'de> Deserialize<'de> + Default>(dir: &Path, name: &str) -> T {
    fs::read(dir.join(name))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn write<T: Serialize>(dir: &Path, name: &str, value: &T) -> io::Result<()> {
    let path = dir.join(name);
    let temp = path.with_extension("json.tmp");
    let file = File::create(&temp)?;
    serde_json::to_writer(&file, value)?;
    file.sync_all()?;
    fs::rename(temp, path)
}
