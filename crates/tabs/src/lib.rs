//! TabManager: pure state machine (no CEF, no I/O, no clock of its own).
//!
//! States: Active -> Background -> Discarded.
//! The manager never touches a browser. Every operation returns [`Action`]s
//! that the UI layer executes on CEF, which keeps the logic fully testable and
//! keeps the tab-switch path to a single `WasHidden(false)`.
//!
//! Time is injected (`now_ms`, monotonic milliseconds) so tests are exact.

pub mod pressure;

use std::collections::{HashMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabState {
    /// Visible, has a live browser.
    Active,
    /// Hidden (`WasHidden(true)`), has a live browser.
    Background,
    /// Browser destroyed; only the snapshot (url/title/favicon/scroll) remains.
    Discarded,
}

/// Work for the UI layer to perform on CEF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Create a browser for the tab and load its snapshot (url, scroll).
    CreateBrowser(TabId),
    /// `WasHidden(true)`.
    Hide(TabId),
    /// `WasHidden(false)`: the only thing the switch path does for a live tab.
    Show(TabId),
    /// Destroy the browser instance; the snapshot is kept.
    DestroyBrowser(TabId),
}

/// Why a tab cannot be discarded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exemption {
    Active,
    Pinned,
    PlayingAudio,
    Downloading,
    DevToolsOpen,
    UnsavedFormInput,
    AlreadyDiscarded,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    UnknownTab(TabId),
    Exempt(Exemption),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub url: String,
    pub title: String,
    pub favicon: Option<String>,
    pub scroll: (i32, i32),
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub id: TabId,
    pub state: TabState,
    pub snapshot: Snapshot,
    pub pinned: bool,
    pub audible: bool,
    pub downloading: bool,
    pub devtools_open: bool,
    pub unsaved_form: bool,
    pub last_active_ms: u64,
}

impl Tab {
    /// First exemption that forbids discarding, if any. Order is stable.
    pub fn exemption(&self) -> Option<Exemption> {
        match self.state {
            TabState::Active => Some(Exemption::Active),
            TabState::Discarded => Some(Exemption::AlreadyDiscarded),
            TabState::Background => {
                if self.pinned {
                    Some(Exemption::Pinned)
                } else if self.audible {
                    Some(Exemption::PlayingAudio)
                } else if self.downloading {
                    Some(Exemption::Downloading)
                } else if self.devtools_open {
                    Some(Exemption::DevToolsOpen)
                } else if self.unsaved_form {
                    Some(Exemption::UnsavedFormInput)
                } else {
                    None
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// Idle time in a non-active state before a tab is discarded. Default 10 min.
    pub idle_timeout_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            idle_timeout_ms: 10 * 60 * 1000,
        }
    }
}

pub struct TabManager {
    cfg: Config,
    tabs: HashMap<TabId, Tab>,
    order: Vec<TabId>,
    active: Option<TabId>,
    next_id: u64,
}

impl TabManager {
    pub fn new(cfg: Config) -> Self {
        TabManager {
            cfg,
            tabs: HashMap::new(),
            order: Vec::new(),
            active: None,
            next_id: 1,
        }
    }

    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.tabs.get(&id)
    }
    pub fn active(&self) -> Option<TabId> {
        self.active
    }
    pub fn order(&self) -> &[TabId] {
        &self.order
    }
    pub fn len(&self) -> usize {
        self.tabs.len()
    }
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    fn tab_mut(&mut self, id: TabId) -> Result<&mut Tab, Error> {
        self.tabs.get_mut(&id).ok_or(Error::UnknownTab(id))
    }

    /// Open a tab and make it active. The previous active tab is hidden.
    pub fn open(&mut self, url: &str, now_ms: u64) -> (TabId, Vec<Action>) {
        let id = TabId(self.next_id);
        self.next_id += 1;
        let mut actions = Vec::new();
        if let Some(prev) = self.active.take() {
            self.demote(prev, now_ms, &mut actions);
        }
        self.tabs.insert(
            id,
            Tab {
                id,
                state: TabState::Active,
                snapshot: Snapshot {
                    url: url.to_string(),
                    ..Snapshot::default()
                },
                pinned: false,
                audible: false,
                downloading: false,
                devtools_open: false,
                unsaved_form: false,
                last_active_ms: now_ms,
            },
        );
        self.order.push(id);
        self.active = Some(id);
        actions.push(Action::CreateBrowser(id));
        (id, actions)
    }

    /// Insert a tab that starts discarded (session restore: only the active
    /// tab is restored eagerly, the rest stay cold).
    pub fn open_discarded(&mut self, snapshot: Snapshot, now_ms: u64) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.insert(
            id,
            Tab {
                id,
                state: TabState::Discarded,
                snapshot,
                pinned: false,
                audible: false,
                downloading: false,
                devtools_open: false,
                unsaved_form: false,
                last_active_ms: now_ms,
            },
        );
        self.order.push(id);
        id
    }

    fn demote(&mut self, id: TabId, now_ms: u64, out: &mut Vec<Action>) {
        if let Some(t) = self.tabs.get_mut(&id) {
            t.state = TabState::Background;
            t.last_active_ms = now_ms;
            out.push(Action::Hide(id));
        }
    }

    /// Switch to `id`. A live background tab costs exactly one `Show`.
    /// A discarded tab is recreated (cold path; call [`prewarm`] on hover to
    /// move that cost off the click).
    pub fn activate(&mut self, id: TabId, now_ms: u64) -> Result<Vec<Action>, Error> {
        if !self.tabs.contains_key(&id) {
            return Err(Error::UnknownTab(id));
        }
        let mut actions = Vec::new();
        if self.active == Some(id) {
            return Ok(actions);
        }
        let target_state = self.tabs[&id].state;
        if let Some(prev) = self.active.take() {
            self.demote(prev, now_ms, &mut actions);
        }
        let t = self.tab_mut(id)?;
        t.state = TabState::Active;
        t.last_active_ms = now_ms;
        match target_state {
            TabState::Background => actions.push(Action::Show(id)),
            TabState::Discarded => actions.push(Action::CreateBrowser(id)),
            TabState::Active => {}
        }
        self.active = Some(id);
        Ok(actions)
    }

    /// Hover hint: start restoring a discarded tab (Discarded -> Background)
    /// so a following click only needs `Show`. No-op for any other state.
    pub fn prewarm(&mut self, id: TabId, now_ms: u64) -> Result<Vec<Action>, Error> {
        let t = self.tab_mut(id)?;
        if t.state != TabState::Discarded {
            return Ok(Vec::new());
        }
        t.state = TabState::Background;
        t.last_active_ms = now_ms;
        Ok(vec![Action::CreateBrowser(id), Action::Hide(id)])
    }

    /// Background -> Discarded, unless exempt.
    pub fn discard(&mut self, id: TabId) -> Result<Vec<Action>, Error> {
        let t = self.tab_mut(id)?;
        if let Some(e) = t.exemption() {
            return Err(Error::Exempt(e));
        }
        t.state = TabState::Discarded;
        Ok(vec![Action::DestroyBrowser(id)])
    }

    /// Discard every eligible background tab idle for at least the timeout.
    pub fn tick(&mut self, now_ms: u64) -> Vec<Action> {
        let timeout = self.cfg.idle_timeout_ms;
        let ids: Vec<TabId> = self
            .order
            .iter()
            .copied()
            .filter(|id| {
                let t = &self.tabs[id];
                t.exemption().is_none() && now_ms.saturating_sub(t.last_active_ms) >= timeout
            })
            .collect();
        ids.into_iter()
            .flat_map(|id| self.discard(id).unwrap_or_default())
            .collect()
    }

    /// Memory pressure: discard up to `max` eligible tabs, least recently used
    /// first (ties broken by tab order).
    pub fn discard_for_pressure(&mut self, max: usize) -> Vec<Action> {
        let mut cands: Vec<(u64, usize, TabId)> = self
            .order
            .iter()
            .enumerate()
            .filter_map(|(i, id)| {
                let t = &self.tabs[id];
                t.exemption()
                    .is_none()
                    .then_some((t.last_active_ms, i, *id))
            })
            .collect();
        cands.sort();
        cands
            .into_iter()
            .take(max)
            .flat_map(|(_, _, id)| self.discard(id).unwrap_or_default())
            .collect()
    }

    /// Close a tab. Closing the active tab activates the most recently used
    /// remaining tab.
    pub fn close(&mut self, id: TabId, now_ms: u64) -> Result<Vec<Action>, Error> {
        let t = self.tabs.remove(&id).ok_or(Error::UnknownTab(id))?;
        self.order.retain(|x| *x != id);
        let mut actions = Vec::new();
        if t.state != TabState::Discarded {
            actions.push(Action::DestroyBrowser(id));
        }
        if self.active == Some(id) {
            self.active = None;
            let next = self
                .order
                .iter()
                .copied()
                .max_by_key(|i| self.tabs[i].last_active_ms);
            if let Some(n) = next {
                actions.extend(self.activate(n, now_ms)?);
            }
        }
        Ok(actions)
    }

    // ---- snapshot and exemption inputs (fed by CEF handlers) ----

    pub fn set_url(&mut self, id: TabId, v: &str) -> Result<(), Error> {
        self.tab_mut(id)?.snapshot.url = v.to_string();
        Ok(())
    }
    pub fn set_title(&mut self, id: TabId, v: &str) -> Result<(), Error> {
        self.tab_mut(id)?.snapshot.title = v.to_string();
        Ok(())
    }
    pub fn set_favicon(&mut self, id: TabId, v: Option<&str>) -> Result<(), Error> {
        self.tab_mut(id)?.snapshot.favicon = v.map(str::to_string);
        Ok(())
    }
    pub fn set_scroll(&mut self, id: TabId, x: i32, y: i32) -> Result<(), Error> {
        self.tab_mut(id)?.snapshot.scroll = (x, y);
        Ok(())
    }
    pub fn set_pinned(&mut self, id: TabId, v: bool) -> Result<(), Error> {
        self.tab_mut(id)?.pinned = v;
        Ok(())
    }
    pub fn set_audible(&mut self, id: TabId, v: bool) -> Result<(), Error> {
        self.tab_mut(id)?.audible = v;
        Ok(())
    }
    pub fn set_downloading(&mut self, id: TabId, v: bool) -> Result<(), Error> {
        self.tab_mut(id)?.downloading = v;
        Ok(())
    }
    pub fn set_devtools_open(&mut self, id: TabId, v: bool) -> Result<(), Error> {
        self.tab_mut(id)?.devtools_open = v;
        Ok(())
    }
    pub fn set_unsaved_form(&mut self, id: TabId, v: bool) -> Result<(), Error> {
        self.tab_mut(id)?.unsaved_form = v;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;

    fn mgr() -> TabManager {
        TabManager::new(Config::default())
    }

    /// Two tabs: `a` background, `b` active.
    fn two(m: &mut TabManager) -> (TabId, TabId) {
        let (a, _) = m.open("https://a.example/", 0);
        let (b, _) = m.open("https://b.example/", 1);
        (a, b)
    }

    // ---------------- transitions ----------------

    #[test]
    fn open_makes_active_and_hides_previous() {
        let mut m = mgr();
        let (a, acts) = m.open("https://a/", 0);
        assert_eq!(acts, vec![Action::CreateBrowser(a)]);
        let (b, acts) = m.open("https://b/", 5);
        assert_eq!(acts, vec![Action::Hide(a), Action::CreateBrowser(b)]);
        assert_eq!(m.get(a).unwrap().state, TabState::Background);
        assert_eq!(m.get(b).unwrap().state, TabState::Active);
        assert_eq!(m.active(), Some(b));
    }

    #[test]
    fn active_to_background_on_switch() {
        let mut m = mgr();
        let (a, b) = two(&mut m);
        m.activate(a, 10).unwrap();
        assert_eq!(m.get(b).unwrap().state, TabState::Background);
        assert_eq!(m.get(b).unwrap().last_active_ms, 10);
    }

    #[test]
    fn background_to_active_is_only_show() {
        let mut m = mgr();
        let (a, b) = two(&mut m);
        let acts = m.activate(a, 10).unwrap();
        // Hide the old one, then the single Show: no create, no destroy.
        assert_eq!(acts, vec![Action::Hide(b), Action::Show(a)]);
        assert_eq!(m.get(a).unwrap().state, TabState::Active);
    }

    #[test]
    fn activating_active_tab_is_noop() {
        let mut m = mgr();
        let (_, b) = two(&mut m);
        assert!(m.activate(b, 10).unwrap().is_empty());
    }

    #[test]
    fn background_to_discarded_keeps_snapshot() {
        let mut m = mgr();
        let (a, _) = two(&mut m);
        m.set_title(a, "A").unwrap();
        m.set_favicon(a, Some("fav")).unwrap();
        m.set_scroll(a, 3, 400).unwrap();
        m.set_url(a, "https://a.example/page").unwrap();
        assert_eq!(m.discard(a).unwrap(), vec![Action::DestroyBrowser(a)]);
        let t = m.get(a).unwrap();
        assert_eq!(t.state, TabState::Discarded);
        assert_eq!(t.snapshot.url, "https://a.example/page");
        assert_eq!(t.snapshot.title, "A");
        assert_eq!(t.snapshot.favicon.as_deref(), Some("fav"));
        assert_eq!(t.snapshot.scroll, (3, 400));
    }

    #[test]
    fn discarded_to_active_recreates_browser() {
        let mut m = mgr();
        let (a, b) = two(&mut m);
        m.discard(a).unwrap();
        let acts = m.activate(a, 20).unwrap();
        assert_eq!(acts, vec![Action::Hide(b), Action::CreateBrowser(a)]);
        assert_eq!(m.get(a).unwrap().state, TabState::Active);
        // Snapshot survives the round trip.
        assert_eq!(m.get(a).unwrap().snapshot.url, "https://a.example/");
    }

    #[test]
    fn prewarm_moves_discarded_to_background_then_click_is_show() {
        let mut m = mgr();
        let (a, b) = two(&mut m);
        m.discard(a).unwrap();
        let acts = m.prewarm(a, 20).unwrap();
        assert_eq!(acts, vec![Action::CreateBrowser(a), Action::Hide(a)]);
        assert_eq!(m.get(a).unwrap().state, TabState::Background);
        let acts = m.activate(a, 30).unwrap();
        assert_eq!(acts, vec![Action::Hide(b), Action::Show(a)]);
    }

    #[test]
    fn prewarm_is_noop_unless_discarded() {
        let mut m = mgr();
        let (a, b) = two(&mut m);
        assert!(m.prewarm(a, 5).unwrap().is_empty());
        assert!(m.prewarm(b, 5).unwrap().is_empty());
        assert_eq!(m.get(a).unwrap().state, TabState::Background);
        assert_eq!(m.get(b).unwrap().state, TabState::Active);
    }

    #[test]
    fn active_cannot_go_directly_to_discarded() {
        let mut m = mgr();
        let (_, b) = two(&mut m);
        assert_eq!(m.discard(b), Err(Error::Exempt(Exemption::Active)));
    }

    #[test]
    fn discarding_discarded_is_rejected() {
        let mut m = mgr();
        let (a, _) = two(&mut m);
        m.discard(a).unwrap();
        assert_eq!(
            m.discard(a),
            Err(Error::Exempt(Exemption::AlreadyDiscarded))
        );
    }

    #[test]
    fn unknown_tab_errors() {
        let mut m = mgr();
        let x = TabId(99);
        assert_eq!(m.activate(x, 0), Err(Error::UnknownTab(x)));
        assert_eq!(m.discard(x), Err(Error::UnknownTab(x)));
        assert_eq!(m.prewarm(x, 0), Err(Error::UnknownTab(x)));
        assert_eq!(m.close(x, 0), Err(Error::UnknownTab(x)));
        assert_eq!(m.set_pinned(x, true), Err(Error::UnknownTab(x)));
    }

    // ---------------- every exemption ----------------

    fn exempt_case(set: impl Fn(&mut TabManager, TabId), want: Exemption) {
        let mut m = mgr();
        let (a, _) = two(&mut m);
        set(&mut m, a);
        assert_eq!(m.discard(a), Err(Error::Exempt(want)));
        // Idle timeout must not override the exemption either.
        assert!(m.tick(100 * MIN).is_empty());
        assert_eq!(m.get(a).unwrap().state, TabState::Background);
        // Nor memory pressure.
        assert!(m.discard_for_pressure(10).is_empty());
        assert_eq!(m.get(a).unwrap().state, TabState::Background);
    }

    #[test]
    fn exempt_pinned() {
        exempt_case(|m, t| m.set_pinned(t, true).unwrap(), Exemption::Pinned);
    }
    #[test]
    fn exempt_playing_audio() {
        exempt_case(
            |m, t| m.set_audible(t, true).unwrap(),
            Exemption::PlayingAudio,
        );
    }
    #[test]
    fn exempt_downloading() {
        exempt_case(
            |m, t| m.set_downloading(t, true).unwrap(),
            Exemption::Downloading,
        );
    }
    #[test]
    fn exempt_devtools_open() {
        exempt_case(
            |m, t| m.set_devtools_open(t, true).unwrap(),
            Exemption::DevToolsOpen,
        );
    }
    #[test]
    fn exempt_unsaved_form_input() {
        exempt_case(
            |m, t| m.set_unsaved_form(t, true).unwrap(),
            Exemption::UnsavedFormInput,
        );
    }

    #[test]
    fn exemption_lifted_allows_discard() {
        let mut m = mgr();
        let (a, _) = two(&mut m);
        m.set_audible(a, true).unwrap();
        assert!(m.discard(a).is_err());
        m.set_audible(a, false).unwrap();
        assert!(m.discard(a).is_ok());
    }

    // ---------------- idle timeout ----------------

    #[test]
    fn idle_timeout_default_is_ten_minutes() {
        assert_eq!(Config::default().idle_timeout_ms, 10 * MIN);
    }

    #[test]
    fn tick_discards_only_after_timeout() {
        let mut m = mgr();
        let (a, _) = two(&mut m); // a last active at t=1 (demoted when b opened)
        assert!(m.tick(1 + 10 * MIN - 1).is_empty());
        assert_eq!(m.tick(1 + 10 * MIN), vec![Action::DestroyBrowser(a)]);
        assert_eq!(m.get(a).unwrap().state, TabState::Discarded);
    }

    #[test]
    fn tick_never_discards_active_tab() {
        let mut m = mgr();
        let (_, b) = two(&mut m);
        m.tick(1000 * MIN);
        assert_eq!(m.get(b).unwrap().state, TabState::Active);
    }

    #[test]
    fn tick_honours_custom_timeout() {
        let mut m = TabManager::new(Config {
            idle_timeout_ms: 1000,
        });
        let (a, _) = two(&mut m);
        assert_eq!(m.tick(1001), vec![Action::DestroyBrowser(a)]);
    }

    // ---------------- memory pressure ----------------

    #[test]
    fn pressure_discards_lru_first_and_respects_max() {
        let mut m = mgr();
        let (a, _) = m.open("a", 0);
        let (b, _) = m.open("b", 10);
        let (c, _) = m.open("c", 20);
        let (d, _) = m.open("d", 30); // active; a,b,c background (idle since 10,20,30)
        let acts = m.discard_for_pressure(2);
        assert_eq!(
            acts,
            vec![Action::DestroyBrowser(a), Action::DestroyBrowser(b)]
        );
        assert_eq!(m.get(c).unwrap().state, TabState::Background);
        assert_eq!(m.get(d).unwrap().state, TabState::Active);
    }

    #[test]
    fn pressure_skips_exempt_but_takes_next() {
        let mut m = mgr();
        let (a, _) = m.open("a", 0);
        let (b, _) = m.open("b", 10);
        m.open("c", 20);
        m.set_pinned(a, true).unwrap();
        assert_eq!(m.discard_for_pressure(1), vec![Action::DestroyBrowser(b)]);
    }

    // ---------------- close / restore ----------------

    #[test]
    fn close_active_activates_most_recently_used() {
        let mut m = mgr();
        let (a, _) = m.open("a", 0);
        let (b, _) = m.open("b", 10);
        let (c, _) = m.open("c", 20);
        // b was demoted at t=20, a at t=10 -> b is the MRU.
        let acts = m.close(c, 30).unwrap();
        assert_eq!(acts, vec![Action::DestroyBrowser(c), Action::Show(b)]);
        assert_eq!(m.active(), Some(b));
        assert_eq!(m.get(a).unwrap().state, TabState::Background);
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn close_discarded_tab_destroys_nothing() {
        let mut m = mgr();
        let (a, _) = two(&mut m);
        m.discard(a).unwrap();
        assert!(m.close(a, 5).unwrap().is_empty());
        assert!(m.get(a).is_none());
    }

    #[test]
    fn close_last_tab_leaves_no_active() {
        let mut m = mgr();
        let (a, _) = m.open("a", 0);
        m.close(a, 1).unwrap();
        assert_eq!(m.active(), None);
        assert!(m.is_empty());
    }

    #[test]
    fn session_restore_only_active_is_live() {
        let mut m = mgr();
        let cold = m.open_discarded(
            Snapshot {
                url: "https://old/".into(),
                title: "Old".into(),
                favicon: None,
                scroll: (0, 250),
            },
            0,
        );
        let (live, acts) = m.open("https://now/", 1);
        assert_eq!(acts, vec![Action::CreateBrowser(live)]);
        assert_eq!(m.get(cold).unwrap().state, TabState::Discarded);
        assert_eq!(m.get(cold).unwrap().snapshot.scroll, (0, 250));
    }
}

// Download state enum for tracking download progress

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadState {
    InProgress,
    Complete,
    Cancelled,
    Error,
}

// Download info tracked when a download starts

#[derive(Clone, Debug)]
pub struct DownloadInfo {
    pub url: String,
    pub suggested_filename: String,
    pub total_bytes: u64,
    pub current_bytes: u64,
    pub state: DownloadState,
}

// History entry
#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visited_at: u64,
}

// History management — uses VecDeque for O(1) eviction of the oldest entry.
pub struct History {
    entries: VecDeque<HistoryEntry>,
    max_entries: usize,
}

impl History {
    pub fn new(max_entries: usize) -> Self {
        History {
            entries: VecDeque::new(),
            max_entries,
        }
    }

    pub fn add(&mut self, entry: HistoryEntry) {
        self.entries.push_back(entry);
        if self.entries.len() > self.max_entries {
            self.entries.pop_front();
        }
    }

    pub fn get(&self, index: usize) -> Option<&HistoryEntry> {
        self.entries.get(index)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}
// Bookmark entry
#[derive(Clone, Debug)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
    pub favicon: Option<String>,
}

// Bookmark manager
pub struct Bookmarks {
    bookmarks: Vec<Bookmark>,
}

impl Bookmarks {
    pub fn new() -> Self {
        Bookmarks {
            bookmarks: Vec::new(),
        }
    }

    pub fn add(&mut self, bookmark: Bookmark) {
        self.bookmarks.push(bookmark);
    }

    pub fn get(&self, index: usize) -> Option<&Bookmark> {
        self.bookmarks.get(index)
    }

    pub fn len(&self) -> usize {
        self.bookmarks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bookmarks.is_empty()
    }

    pub fn remove(&mut self, index: usize) -> Option<Bookmark> {
        Some(self.bookmarks.remove(index))
    }

    pub fn clear(&mut self) {
        self.bookmarks.clear();
    }
}

impl Default for Bookmarks {
    fn default() -> Self {
        Self::new()
    }
}

// Keyboard shortcut modifier
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Modifier {
    Shift,
    Ctrl,
    Alt,
    Meta,
}

// Keyboard shortcut definition
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub modifier: Modifier,
    pub key: KeyCode,
}

// Key codes for shortcuts
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyCode {
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Tab,
    Return,
    Escape,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Num0,
    Num1,
    Num2,
    Num3,
    Num4,
    Num5,
    Num6,
    Num7,
    Num8,
    Num9,
}

// Shortcut manager
pub struct ShortcutManager {
    shortcuts: Vec<Shortcut>,
    handlers: HashMap<Shortcut, Box<dyn Fn() + Send + Sync>>,
}

impl ShortcutManager {
    pub fn new() -> Self {
        ShortcutManager {
            shortcuts: Vec::new(),
            handlers: HashMap::new(),
        }
    }

    pub fn register(&mut self, shortcut: Shortcut, handler: Box<dyn Fn() + Send + Sync>) {
        self.shortcuts.push(shortcut);
        self.handlers.insert(shortcut, handler);
    }

    pub fn trigger(&self, shortcut: &Shortcut) -> Option<&(dyn Fn() + Send + Sync)> {
        self.handlers.get(shortcut).map(|b| b.as_ref())
    }

    pub fn list(&self) -> &[Shortcut] {
        &self.shortcuts
    }
}

impl Default for ShortcutManager {
    fn default() -> Self {
        Self::new()
    }
}

// Tab indent level
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabIndent {
    Compact,
    Normal,
    Wide,
}

// Tab styling
#[derive(Clone, Debug)]
pub struct TabStyle {
    pub indent: TabIndent,
    pub closable: bool,
    pub removable: bool,
}

// Apply tab style
impl Tab {
    pub fn with_style(self, _style: TabStyle) -> Self {
        // Apply styling preferences
        self
    }
}

// Default tab style
pub const DEFAULT_TAB_STYLE: TabStyle = TabStyle {
    indent: TabIndent::Normal,
    closable: true,
    removable: false,
};
// Session Restore / History Feature
// Saves previously opened tabs for later restore

// Session data saved for tab restore functionality
#[derive(Clone, Debug)]
pub struct SessionData {
    pub tab_id: TabId,
    pub url: String,
    pub title: String,
    pub state: TabState,
    pub pinned: bool,
    pub audible: bool,
    pub devtools_open: bool,
    pub unsaved_form: bool,
    pub last_active_ms: u64,
}

// Session manager configuration
#[derive(Clone, Debug)]
pub struct SessionConfig {
    /// Maximum number of sessions to keep (0 = unlimited)
    pub max_sessions: usize,
    /// Whether to automatically save tabs
    pub auto_save: bool,
}

impl Default for SessionConfig {
    fn default() -> Self {
        SessionConfig {
            max_sessions: 50,
            auto_save: true,
        }
    }
}

// Session manager for saving and restoring tab sessions
pub struct SessionManager {
    sessions: Vec<SessionData>,
    config: SessionConfig,
}

impl SessionManager {
    /// Create new session manager with configuration
    pub fn new(config: SessionConfig) -> Self {
        SessionManager {
            sessions: Vec::new(),
            config,
        }
    }

    /// Save the current state of a tab for later restore
    pub fn save_tab(&mut self, tab_id: TabId, state: TabState, url: &str, title: &str) {
        // Check if we already have a session for this tab
        if let Some(pos) = self.sessions.iter().position(|s| s.tab_id == tab_id) {
            // Update existing session
            self.sessions[pos].url = url.to_string();
            self.sessions[pos].title = title.to_string();
            self.sessions[pos].state = state;
            self.sessions[pos].last_active_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
        } else if self.sessions.len() >= self.config.max_sessions && self.config.max_sessions > 0 {
            // Remove oldest session and add new one
            self.sessions.remove(0);
            self.sessions.push(SessionData {
                tab_id,
                url: url.to_string(),
                title: title.to_string(),
                state,
                pinned: false,
                audible: false,
                devtools_open: false,
                unsaved_form: false,
                last_active_ms: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64,
            });
        } else {
            // Add new session within limit
            self.sessions.push(SessionData {
                tab_id,
                url: url.to_string(),
                title: title.to_string(),
                state,
                pinned: false,
                audible: false,
                devtools_open: false,
                unsaved_form: false,
                last_active_ms: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64,
            });
        }
    }

    /// Restore a tab session by index
    pub fn restore_tab(&self, index: usize) -> Option<SessionData> {
        self.sessions.get(index).cloned()
    }

    /// Get a session by index
    pub fn get_session(&self, index: usize) -> Option<&SessionData> {
        self.sessions.get(index)
    }

    /// Get the number of saved sessions
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    /// Whether there are no saved sessions
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }

    /// Clear all saved sessions
    pub fn clear(&mut self) {
        self.sessions.clear();
    }

    /// Get all saved sessions
    pub fn sessions(&self) -> &[SessionData] {
        &self.sessions
    }

    /// Set maximum number of sessions to keep
    pub fn set_max_sessions(&mut self, max: usize) {
        self.config.max_sessions = max;
        // Trim oldest entries if we now exceed the new max
        if max > 0 && self.sessions.len() > max {
            self.sessions.drain(0..self.sessions.len() - max);
        }
    }

    /// Get maximum number of sessions
    pub fn max_sessions(&self) -> usize {
        self.config.max_sessions
    }

    /// Whether auto-save is enabled
    pub fn auto_save(&self) -> bool {
        self.config.auto_save
    }

    /// Toggle auto-save
    pub fn set_auto_save(&mut self, enable: bool) {
        self.config.auto_save = enable;
    }
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new(SessionConfig::default())
    }
}
