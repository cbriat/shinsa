//! Local browser interface: a small HTTP server on 127.0.0.1 with a JSON API.
//! Requests must carry the random token printed at startup, and the Host
//! header must be the loopback address (blocks other web pages and DNS rebinding).

use crate::creds;
use crate::http::Download;
use crate::model::{ArchiveItem, Assignment, Candidate, InviteOptions, Paper, PaperInfo, Review, ReviewDates, RoleKind};
use crate::papercept::{ContactOptions, EXTENSIONS, SITES, Session, extension_steps, same_id};
use crate::scheduler::{self, State, Store};
use crate::templates::{self, Templates};
use crate::notes::{Kind, Notes, Repeat, ThanksSettings};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
use std::sync::mpsc;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Request, Response, Server};

const INDEX: &str = include_str!("../assets/index.html");
const MAX_ATTACHMENT: usize = 5 * 1024 * 1024;

/// Start the local server on a background thread; returns the page's address.
pub fn start(trace: Option<PathBuf>) -> Result<String> {
    let server = Server::http("127.0.0.1:0").map_err(|e| anyhow!("cannot start the local server: {e}"))?;
    let port = server.server_addr().to_ip().context("no local port")?.port();
    let token = random_token();
    let url = format!("http://127.0.0.1:{port}/?t={token}");
    std::thread::spawn(move || {
        let mut app = App::new(trace, token, port);
        loop {
            match server.recv_timeout(Duration::from_secs(20)) {
                Ok(Some(rq)) => app.handle(rq),
                Ok(None) => {}
                Err(e) => {
                    eprintln!("local server stopped: {e}");
                    std::process::exit(1);
                }
            }
            app.tick();
        }
    });
    Ok(url)
}

/// The app in a web browser instead of its own windows.
pub fn serve(trace: Option<PathBuf>, open_browser: bool) -> Result<()> {
    let url = start(trace)?;
    println!("Shinsa is running at\n  {url}\nKeep this window open while you work. Press Ctrl+C to quit.");
    if open_browser {
        let _ = open_with_system(std::path::Path::new(&url), "open");
    }
    loop {
        std::thread::park();
    }
}

fn random_token() -> String {
    let mut b = [0u8; 16];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_err() {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        b = (t ^ (std::process::id() as u128) << 64).to_le_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

enum Act {
    Contact { cc: String, opts: ContactOptions, attachment: Option<(String, Vec<u8>)> },
    Cancel,
    /// Undo the cancellation of canceled requests.
    Uncancel,
    Extend { days: u32 },
    /// Several extensions in a row, up to this date.
    ExtendTo { until: chrono::NaiveDate },
}

struct PlanItem {
    review: Review,
    subject: String,
    message: String,
    skip: Option<String>,
    /// What will happen, shown in the preview ("October 6 → October 24, 2026: 14 + 3 + 1 days").
    note: String,
}

struct Plan {
    act: Act,
    items: Vec<PlanItem>,
    /// Extensions and cancellations: the message sent through "Contact the
    /// reviewer" after each one that worked (extensions: filled in with the
    /// new due date the site answered).
    notice: Option<Notice>,
}

struct Notice {
    subject: String,
    message: String,
    cc: String,
    opts: ContactOptions,
}

struct App {
    trace: Option<PathBuf>,
    token: String,
    port: u16,
    session: Option<Session>,
    papers: Vec<Paper>,
    reviews: Vec<Review>,
    plans: HashMap<u64, Plan>,
    next_plan: u64,
    store: Store,
    last_check: Option<Instant>,
    /// Ranked reviewer candidates per paper id (the Reviewers list plus PIN
    /// database hits), kept so searches do not reload the 30 MB page.
    cands: HashMap<String, (PaperInfo, Vec<Candidate>)>,
    /// Reviewers looked up by PIN in the PIN database (right-click → Reviewer details).
    people: HashMap<String, Candidate>,
    /// The copy of the sites' lists kept on this computer (sitecache.rs).
    cache: crate::sitecache::SiteCache,
    /// Papers whose Reviewers list in `cands` comes from that copy: when it was read.
    cands_stored: HashMap<String, String>,
    /// Archives already read (paper id → items), for the history window.
    archives: HashMap<String, Vec<ArchiveItem>>,
    /// Review Details dates already read, for the date placeholders.
    dates: HashMap<String, ReviewDates>,
    /// The reviewer workspace rows last loaded.
    assignments: Vec<Assignment>,
    /// Files downloaded this session, served at /file/<index>.
    files: Vec<Stored>,
    /// Raised whenever reviews are re-read without the page asking (automatic
    /// invitations), so the page knows to fetch them again.
    reviews_rev: u64,
    /// PaperPlaza's letters as message templates, per "site|journal".
    site_letters: HashMap<String, Vec<crate::templates::Template>>,
    /// Thank-you notes the site's list offers in the open journal (for
    /// agreeing, for the review), for the menus; None when not known.
    unthanked: Option<[usize; 2]>,
    last_count: Option<Instant>,
    /// When the open workspace was entered and not yet loaded by the page:
    /// the background checks wait for that first load (at most two minutes).
    entered: Option<Instant>,
    /// The last list read from PaperPlaza, which a second tab shows without
    /// reading it again: (include_all, reviewer, when, warnings).
    loaded: Option<(bool, bool, chrono::DateTime<chrono::Local>, Vec<String>)>,
    /// When the open journal's reviews were last read again for the alerts.
    last_watch: Option<Instant>,
    /// What the reviewer list covers.
    scope: Scope,
    /// The other sites logged in to (switched away from, or read for "All
    /// sites"), with what was shown there.
    parked: HashMap<String, Parked>,
    /// Each site's reviewer list (every journal and conference), as last read.
    rows: HashMap<String, SiteRows>,
    /// Sites being read in the background (their logins are away meanwhile).
    reading: BTreeSet<String>,
    /// Background reads report here.
    done_tx: mpsc::Sender<SiteDone>,
    done_rx: mpsc::Receiver<SiteDone>,
    /// Raised at logout: reads started before then are dropped.
    generation: u64,
    /// Sites Connect could not log in to, with why.
    failed: HashMap<String, String>,
}

/// What the reviewer list covers: the open journal, every journal and
/// conference of the site, or those of every site with a saved password.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Scope {
    #[default]
    Journal,
    Site,
    All,
}

impl Scope {
    fn parse(input: &Value) -> Scope {
        match input.get("scope").and_then(Value::as_str) {
            Some("site") => Scope::Site,
            Some("all") => Scope::All,
            Some(_) => Scope::Journal,
            // Before the menu: the "All journals and conferences" box.
            None if input.get("all_journals").and_then(Value::as_bool).unwrap_or(false) => Scope::All,
            None => Scope::Journal,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Scope::Journal => "journal",
            Scope::Site => "site",
            Scope::All => "all",
        }
    }
}

/// A site set aside: its login (away while it is read in the background) and
/// what its window showed, for switching back to it at once.
#[derive(Default)]
struct Parked {
    session: Option<Session>,
    papers: Vec<Paper>,
    reviews: Vec<Review>,
    assignments: Vec<Assignment>,
    loaded: Option<(bool, bool, chrono::DateTime<chrono::Local>, Vec<String>)>,
    scope: Scope,
    unthanked: Option<[usize; 2]>,
}

/// One site's reviewer list as last read.
struct SiteRows {
    list: Vec<Assignment>,
    include_all: bool,
    at: chrono::DateTime<chrono::Local>,
    warnings: Vec<String>,
    /// The read failed (the list is the one before, if any).
    failed: bool,
}

/// A background read of a site's reviewer list, done.
struct SiteDone {
    site: String,
    generation: u64,
    session: Option<Session>,
    include_all: bool,
    result: std::result::Result<(Vec<Assignment>, Vec<String>), String>,
}

/// The display name of a site ("IFAC").
fn site_name(site: &str) -> String {
    SITES.iter().find(|(h, _)| *h == site).map_or_else(|| site.to_string(), |(_, n)| n.to_string())
}

/// Read every journal's and conference's reviewer list of a site, logging
/// in first when there is no login yet; then return to the journal and role
/// that were open. Runs on its own thread.
fn read_site(site: String, session: Option<Session>, new_login: Option<(Option<PathBuf>, bool, String, String)>, include_all: bool, generation: u64) -> SiteDone {
    let mut session = session;
    if session.is_none() {
        if let Some((trace, viewer, login, pw)) = new_login {
            let made = Session::new(trace, viewer).and_then(|s| s.for_site(&site)).and_then(|mut s| s.login(&login, &pw).map(|_| s));
            match made {
                Ok(s) => session = Some(s),
                Err(e) => return SiteDone { site, generation, session: None, include_all, result: Err(format!("could not log in ({e:#})")) },
            }
        }
    }
    let Some(mut s) = session else {
        return SiteDone { site, generation, session: None, include_all, result: Err("not logged in".into()) };
    };
    let (j, r) = (s.journal.clone(), s.role.clone());
    let got = s.with_relogin(|x| x.load_assignments_everywhere(include_all));
    let _ = s.with_relogin(|x| x.restore(j.clone(), r.clone()));
    let result = match got {
        Ok((list, problems)) => {
            let names: HashMap<String, String> = s.journals.iter().map(|j| (j.code.clone(), j.name.trim().to_string())).collect();
            let list = list
                .into_iter()
                .map(|mut a| {
                    a.site = site.clone();
                    if a.venue.is_empty() {
                        a.venue = names.get(&a.journal).cloned().unwrap_or_else(|| a.journal.to_uppercase());
                    }
                    a
                })
                .collect();
            Ok((list, problems))
        }
        Err(e) => Err(format!("{e:#}")),
    };
    SiteDone { site, generation, session: Some(s), include_all, result }
}

/// When an open Shinsa page last said it was there (it does so every minute).
static PAGE_SEEN: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

/// Whether a Shinsa page was open within `d` (Windows: the icon brings that
/// browser window forward instead of opening another tab).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn page_seen_within(d: Duration) -> bool {
    PAGE_SEEN.lock().map(|g| g.is_some_and(|t| t.elapsed() < d)).unwrap_or(false)
}

/// A downloaded file kept in creds::files_dir().
#[derive(Clone)]
struct Stored {
    name: String,
    mime: String,
    path: PathBuf,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PlanRequest {
    action: String,
    review_ids: Vec<String>,
    subject: String,
    cc: String,
    message: String,
    days: u32,
    /// "YYYY-MM-DD": extend until this date instead of by `days`.
    until: String,
    do_not_archive: bool,
    my_eyes_only: bool,
    do_not_copy_me: bool,
    /// Extensions: tell each reviewer the new deadline (subject and message
    /// are then the notice's templates).
    notify: bool,
    attachment_name: String,
    attachment_b64: String,
}

impl App {
    fn new(trace: Option<PathBuf>, token: String, port: u16) -> App {
        let _ = std::fs::remove_dir_all(creds::files_dir());
        let (done_tx, done_rx) = mpsc::channel();
        App {
            trace,
            token,
            port,
            session: None,
            papers: Vec::new(),
            reviews: Vec::new(),
            plans: HashMap::new(),
            next_plan: 1,
            store: Store::load(),
            last_check: None,
            cands: HashMap::new(),
            people: HashMap::new(),
            cache: crate::sitecache::SiteCache::open(creds::load_config().keeps_site_copy().then(crate::sitecache::default_dir)),
            cands_stored: HashMap::new(),
            archives: HashMap::new(),
            dates: HashMap::new(),
            assignments: Vec::new(),
            files: Vec::new(),
            reviews_rev: 0,
            site_letters: HashMap::new(),
            unthanked: None,
            last_count: None,
            entered: None,
            loaded: None,
            last_watch: None,
            scope: Scope::Journal,
            parked: HashMap::new(),
            rows: HashMap::new(),
            reading: BTreeSet::new(),
            done_tx,
            done_rx,
            generation: 0,
            failed: HashMap::new(),
        }
    }

    /// Check the schedules and site notes every few minutes (Settings →
    /// Automation), once a workspace is open, unless paused or outside the
    /// sending hours (then as soon as they allow it).
    fn tick(&mut self) {
        self.drain();
        let Some(site) = self.session.as_ref().filter(|s| s.role.is_some()).map(|s| s.site().to_string()) else { return };
        if self.entered.is_some_and(|t| t.elapsed() < Duration::from_secs(120)) {
            return;
        }
        let cfg = creds::load_config();
        let auto = cfg.automation;
        // The thank-you notes to send, for the menus (only read, so at any hour).
        if self.last_count.is_some_and(|t| t.elapsed() >= auto.every()) {
            self.count_unthanked();
        }
        // The reviews read again for the notifications and the calendar file (only read, so at any hour).
        let n = &cfg.notify;
        let wanted = (cfg!(target_os = "macos") && (n.received || n.overdue || n.ready || n.mine)) || cfg.calendar_file;
        if wanted && self.last_watch.is_none_or(|t| t.elapsed() >= auto.every()) {
            self.last_watch = Some(Instant::now());
            let _ = self.watch();
        }
        let due = self.last_check.is_none_or(|t| t.elapsed() >= auto.every());
        if !due || auto.may_send(chrono::Local::now().naive_local()).is_err() {
            return;
        }
        // Every site's schedules and site notes, not only the open site's.
        let _ = site;
        let n = Notes::load();
        let notes = n.any_on() && !n.journals.is_empty();
        if self.store.has_active() || notes {
            self.last_check = Some(Instant::now());
        }
        if self.store.has_active() {
            let _ = self.run_schedules(None);
        }
        if notes {
            let _ = self.run_notes(None);
        }
    }

    /// Run `op` with a site's login: the open one, one set aside, or a new
    /// login with the password saved for that site (then kept aside).
    fn with_site<T>(&mut self, site: &str, op: impl FnOnce(&mut Session) -> T) -> Result<T> {
        if site == self.main_site() {
            return Ok(op(self.session.as_mut().context("not logged in")?));
        }
        self.wait_for(site);
        let mut session = match self.parked.get_mut(site).and_then(|p| p.session.take()) {
            Some(s) => s,
            None => {
                let login = creds::load_config().login_for(site).unwrap_or_default();
                let pw = Some(&login).filter(|l| !l.is_empty()).and_then(|l| saved_password(site, l))
                    .with_context(|| format!("no password saved for {}", site_name(site)))?;
                let viewer = self.session.as_ref().is_some_and(|s| s.viewer());
                let mut s = Session::new(self.trace.clone(), viewer)?.for_site(site)?;
                s.login(&login, &pw)?;
                s
            }
        };
        let out = op(&mut session);
        self.parked.entry(site.to_string()).or_default().session = Some(session);
        Ok(out)
    }

    /// The sites, open one first, among `sites` (others in the site menu's order).
    fn in_order(&self, sites: impl IntoIterator<Item = String>) -> Vec<String> {
        let mut want: Vec<String> = sites.into_iter().collect();
        want.sort();
        want.dedup();
        let main = self.main_site();
        let mut out: Vec<String> = want.iter().filter(|s| **s == main).cloned().collect();
        out.extend(SITES.iter().map(|(h, _)| h.to_string()).filter(|h| *h != main && want.contains(h)));
        out.extend(want.into_iter().filter(|s| !SITES.iter().any(|(h, _)| h == s) && *s != main));
        out
    }

    /// A line of a report, named after its site when it is not the open one.
    fn on_site(&self, site: &str, line: String) -> String {
        if site == self.main_site() { line } else { format!("{}: {line}", site_name(site)) }
    }

    /// Read the site's thank-you list of the open journal (Associate Editor
    /// role) for the menus' counts.
    fn count_unthanked(&mut self) {
        self.last_count = Some(Instant::now());
        self.unthanked = None;
        let Some(session) = self.session.as_mut().filter(|s| s.role.as_ref().is_some_and(|r| r.kind == RoleKind::Editor)) else { return };
        if let Ok(list) = session.with_relogin(|x| x.unthanked()) {
            self.unthanked = Some(crate::notes::thanks_counts(&list));
        }
    }

    /// Run the schedules, then return to the workspace the user was in and
    /// re-read the reviewers of the papers shown whose schedule did something.
    /// Run the automatic invitations (`only`: one schedule, even paused) of
    /// every site that has some, each with its own login.
    fn run_schedules(&mut self, only: Option<u64>) -> Result<Vec<String>> {
        self.session.as_ref().context("not logged in")?;
        self.store = Store::load();
        let before = self.store.schedules.iter().map(|s| (s.id, fingerprint(s))).collect::<HashMap<_, _>>();
        let sites = self.in_order(
            self.store.schedules.iter().filter(|s| only.map_or(s.state == State::Active, |id| s.id == id)).map(|s| s.site.clone()).filter(|s| !s.is_empty()),
        );
        let mut report = Vec::new();
        for site in sites {
            let got = self.with_site(&site, |session| {
                let (journal, role) = (session.journal.clone(), session.role.clone());
                let mut store = Store::load();
                let lines = scheduler::run(session, &mut store, only);
                let back = session.restore(journal, role);
                (lines, back)
            });
            match got {
                Ok((lines, back)) => {
                    report.extend(lines.into_iter().map(|l| self.on_site(&site, l)));
                    if let Err(e) = back {
                        report.push(self.on_site(&site, format!("could not return to the workspace: {e:#}")));
                    }
                }
                Err(e) => {
                    let line = format!("automatic invitations not run: {e:#}");
                    crate::activity::add(&site, "", "", "problem", "", &line, false);
                    report.push(self.on_site(&site, line));
                }
            }
        }
        self.store = Store::load();
        let session = self.session.as_ref().context("not logged in")?;
        let site = session.site().to_string();
        let here = session.journal.as_ref().map(|j| j.code.clone()).unwrap_or_default();
        let changed: Vec<String> = self
            .store
            .schedules
            .iter()
            .filter(|s| s.site == site && s.journal == here && before.get(&s.id) != Some(&fingerprint(s)))
            .map(|s| s.paper_id.clone())
            .collect();
        for pid in changed {
            if self.papers.iter().any(|p| same_id(&p.id, &pid)) {
                let _ = self.refresh_paper(&pid);
            }
        }
        Ok(report)
    }

    /// Read one paper's reviews again from PaperPlaza.
    fn refresh_paper(&mut self, id: &str) -> Result<()> {
        let paper = self.paper(id)?;
        let session = self.session.as_mut().context("not logged in")?;
        let fresh = session.with_relogin(|s| s.load_reviews_logged(&paper))?;
        self.reviews.retain(|r| r.paper_id != paper.id);
        self.reviews.extend(fresh);
        self.reviews_rev += 1;
        self.after_read();
        self.store_listing();
        Ok(())
    }

    /// Where the open list is kept in the stored copy: site, journal, role, scope.
    fn list_key(&self, include_all: bool, reviewer: bool) -> String {
        let s = self.session.as_ref();
        let role = s.and_then(|x| x.role.as_ref()).map(|r| r.label.as_str()).unwrap_or("");
        let scope = if reviewer { self.scope.name() } else { "journal" };
        format!("{}|{}|{include_all}|{scope}", self.fold_key(), role)
    }

    /// A paper of the open journal in the stored copy.
    fn paper_key(&self, id: &str) -> String {
        format!("{}|{id}", self.fold_key())
    }

    /// Keeps the list just read (once every site of "All sites" is in).
    fn store_listing(&mut self) {
        let Some((include_all, reviewer, _, _)) = self.loaded.clone() else { return };
        if !self.cache.on() || !self.reading.is_empty() {
            return;
        }
        let key = self.list_key(include_all, reviewer);
        let v = self.listing(reviewer, &[]);
        if let Err(e) = self.cache.put_list(&key, v) {
            eprintln!("shinsa: the list could not be stored: {e:#}");
        }
    }

    /// The login a reviewer row belongs to: this site's, or another site's.
    fn session_for(&mut self, site: &str) -> Result<&mut Session> {
        let main = self.main_site();
        if site.is_empty() || site == main {
            return self.session.as_mut().context("not logged in");
        }
        if self.reading.contains(site) {
            bail!("{} is still being read; try again in a moment", site_name(site));
        }
        self.parked.get_mut(site).and_then(|p| p.session.as_mut()).with_context(|| format!("not logged in to {}; reload the list", site_name(site)))
    }

    fn main_site(&self) -> String {
        self.session.as_ref().map(|s| s.site().to_string()).unwrap_or_default()
    }

    /// Log in to every site in use that is not connected yet, all at once.
    /// The site used last (or the first that answers) becomes the open one,
    /// the others are kept aside. Passwords come from `given` (saved when
    /// `remember`) or from the Keychain; sites without one are returned in
    /// `need_password`, failures in each site's `error`.
    fn connect(&mut self, viewer: bool, given: &HashMap<String, String>, remember: bool) -> Result<Value> {
        let mut cfg = creds::load_config();
        let used = cfg.used_sites();
        // A password given for a site not in use (the Site menu asked for it) counts too.
        let mut todo_sites = used.clone();
        for site in given.keys() {
            if !todo_sites.iter().any(|(s, _)| s == site) {
                if let Some(l) = cfg.login_for(site).filter(|l| !l.is_empty()) {
                    todo_sites.push((site.clone(), l));
                }
            }
        }
        if todo_sites.is_empty() {
            bail!("set up a login first (a site, your PIN or e-mail, and the password)");
        }
        let connected = |app: &App, site: &str| app.main_site() == site || app.parked.get(site).is_some_and(|p| p.session.is_some()) || app.reading.contains(site);
        let (mut todo, mut missing) = (Vec::new(), Vec::new());
        for (site, login) in todo_sites {
            if connected(self, &site) {
                continue;
            }
            let typed = given.get(&site).filter(|p| !p.is_empty()).cloned();
            match typed.clone().or_else(|| saved_password(&site, &login)) {
                Some(pw) => todo.push((site, login, pw, typed.is_some())),
                None => missing.push(site),
            }
        }
        let trace = self.trace.clone();
        let done: Vec<(String, String, String, bool, Result<Session>)> = std::thread::scope(|sc| {
            let hs: Vec<_> = todo
                .into_iter()
                .map(|(site, login, pw, typed)| {
                    let trace = trace.clone();
                    sc.spawn(move || {
                        let r = Session::new(trace, viewer).and_then(|s| s.for_site(&site)).and_then(|mut s| s.login(&login, &pw).map(|_| s));
                        (site, login, pw, typed, r)
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().expect("login thread")).collect()
        });
        let fresh = self.session.is_none();
        let mut ok: Vec<(String, Session)> = Vec::new();
        for (site, login, pw, typed, r) in done {
            match r {
                Ok(s) => {
                    self.failed.remove(&site);
                    if typed && remember {
                        if let Err(e) = creds::set_password(&creds::account(&site, &login), &pw) {
                            self.failed.insert(site.clone(), format!("logged in, but the password could not be saved: {e:#}"));
                        }
                    }
                    ok.push((site, s));
                }
                Err(e) => {
                    self.failed.insert(site, format!("{e:#}"));
                }
            }
        }
        if fresh {
            // The site used last opens; otherwise the first in the menu's order.
            let last = cfg.site.clone().unwrap_or_default();
            let pick = ok.iter().position(|(s, _)| *s == last).or(if ok.is_empty() { None } else { Some(0) });
            if let Some(i) = pick {
                let (site, s) = ok.remove(i);
                self.session = Some(s);
                cfg.site = Some(site);
                self.papers.clear();
                self.reviews.clear();
                self.assignments.clear();
                self.loaded = None;
                self.last_check = None;
                self.unthanked = None;
                self.last_count = None;
                self.cands.clear();
                self.people.clear();
                self.archives.clear();
                self.dates.clear();
                self.plans.clear();
            }
        }
        for (site, s) in ok {
            self.parked.entry(site).or_default().session = Some(s);
        }
        cfg.viewer = viewer;
        creds::save_config(&cfg)?;
        if self.session.is_none() && missing.is_empty() {
            let why: Vec<String> = self.failed.iter().map(|(s, e)| format!("{}: {e}", site_name(s))).collect();
            bail!("could not connect ({})", why.join("; "));
        }
        let mut st = self.state();
        st["need_password"] = json!(missing.iter().map(|s| json!({"host": s, "name": site_name(s)})).collect::<Vec<_>>());
        Ok(st)
    }

    /// Set the open site aside with what it shows, to switch back to it at once.
    fn park_current(&mut self) {
        let Some(session) = self.session.take() else { return };
        let site = session.site().to_string();
        let p = Parked {
            session: Some(session),
            papers: std::mem::take(&mut self.papers),
            reviews: std::mem::take(&mut self.reviews),
            assignments: std::mem::take(&mut self.assignments),
            loaded: self.loaded.take(),
            scope: self.scope,
            unthanked: self.unthanked.take(),
        };
        self.parked.insert(site, p);
        self.plans.clear();
        self.cands.clear();
        self.people.clear();
        self.archives.clear();
        self.dates.clear();
        // The automation covers every site: a switch does not make it due. The
        // background checks wait for the new site's list to be read once.
        self.last_count = None;
        self.entered = Some(Instant::now());
        self.last_watch = Some(Instant::now());
    }

    /// The other sites with a login, in the order of the site menu.
    fn other_sites(&self) -> Vec<(String, String)> {
        let main = self.main_site();
        let cfg = creds::load_config();
        SITES.iter().filter(|(h, _)| *h != main).filter_map(|(h, _)| cfg.login_for(h).filter(|l| !l.is_empty()).map(|l| (h.to_string(), l))).collect()
    }

    /// Your review requests: in the open journal, in every journal and
    /// conference of this site, or (`Scope::All`) also in those of the other
    /// sites. The other sites are read in the background, all at once (their
    /// rows join the list as they come, see `drain`); a site already read is
    /// read again only with `refresh_others`.
    fn read_mine(&mut self, include_all: bool, scope: Scope, refresh_others: bool, warnings: &mut Vec<String>) -> Result<Vec<Assignment>> {
        let session = self.session.as_mut().context("not logged in")?;
        let main = session.site().to_string();
        let mut out = read_assignments(session, include_all, scope != Scope::Journal, warnings)?;
        for a in out.iter_mut() {
            a.site = main.clone();
        }
        if scope == Scope::Journal {
            return Ok(out);
        }
        self.rows.insert(main.clone(), SiteRows { list: out.clone(), include_all, at: chrono::Local::now(), warnings: Vec::new(), failed: false });
        if scope == Scope::All {
            self.start_others(include_all, refresh_others, warnings);
            out.extend(self.other_rows());
        }
        Ok(out)
    }

    /// Start reading the other sites that need it, each on its own thread.
    fn start_others(&mut self, include_all: bool, refresh: bool, warnings: &mut Vec<String>) {
        let viewer = self.session.as_ref().is_some_and(|s| s.viewer());
        for (site, login) in self.other_sites() {
            if self.reading.contains(&site) {
                continue;
            }
            let known = self.rows.get(&site).is_some_and(|r| !r.failed && r.include_all == include_all);
            if known && !refresh {
                continue;
            }
            let session = self.parked.get_mut(&site).and_then(|p| p.session.take());
            let new_login = if session.is_some() {
                None
            } else if let Some(pw) = saved_password(&site, &login) {
                Some((self.trace.clone(), viewer, login.clone(), pw))
            } else {
                warnings.push(format!("{}: no password saved for {login}, so its reviews are not listed (log in there once with “Remember the password”)", site_name(&site)));
                continue;
            };
            self.reading.insert(site.clone());
            let (tx, generation) = (self.done_tx.clone(), self.generation);
            std::thread::spawn(move || {
                let _ = tx.send(read_site(site, session, new_login, include_all, generation));
            });
        }
    }

    /// The other sites' rows as last read.
    fn other_rows(&self) -> Vec<Assignment> {
        self.other_sites().iter().filter_map(|(site, _)| self.rows.get(site)).flat_map(|r| r.list.clone()).collect()
    }

    /// Take in the background reads that are done; true if there were any.
    fn drain(&mut self) -> bool {
        let mut any = false;
        while let Ok(d) = self.done_rx.try_recv() {
            self.merge(d);
            any = true;
        }
        if any {
            self.after_merge();
        }
        any
    }

    /// Wait (at most three minutes) for a site being read in the background.
    fn wait_for(&mut self, site: &str) {
        let until = Instant::now() + Duration::from_secs(180);
        while self.reading.contains(site) {
            match self.done_rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(d) => self.merge(d),
                Err(_) => break,
            }
        }
        self.after_merge();
    }

    fn merge(&mut self, d: SiteDone) {
        if d.generation != self.generation {
            // Read before a logout.
            if let Some(mut s) = d.session {
                s.logout();
            }
            return;
        }
        self.reading.remove(&d.site);
        if let Some(mut s) = d.session {
            if d.site == self.main_site() || self.parked.get(&d.site).is_some_and(|p| p.session.is_some()) {
                // Logged in there again meanwhile.
                s.logout();
            } else {
                self.parked.entry(d.site.clone()).or_default().session = Some(s);
            }
        }
        let name = site_name(&d.site);
        let at = chrono::Local::now();
        let rows = match d.result {
            Ok((list, problems)) => SiteRows { list, include_all: d.include_all, at, warnings: problems.into_iter().map(|p| format!("{name}: {p}")).collect(), failed: false },
            Err(e) => {
                let list = self.rows.remove(&d.site).map(|r| r.list).unwrap_or_default();
                SiteRows { list, include_all: d.include_all, at, warnings: vec![format!("{name}: {e}")], failed: true }
            }
        };
        self.rows.insert(d.site, rows);
    }

    /// After background reads: the list shown, when it covers every site.
    fn after_merge(&mut self) {
        let reviewer = self.session.as_ref().and_then(|s| s.role.as_ref()).is_some_and(|r| r.kind == RoleKind::Reviewer);
        if !reviewer || self.scope != Scope::All || self.loaded.is_none() {
            return;
        }
        let main = self.main_site();
        let mut list: Vec<Assignment> = self.assignments.iter().filter(|a| a.site == main).cloned().collect();
        list.extend(self.other_rows());
        self.assignments = list;
        self.reviews_rev += 1;
        self.after_read();
    }

    /// Read the open journal's list again (editor role), for the alerts: the
    /// workspace, then the reviews of the papers that are new, changed, or
    /// have an open review. The table updates within a minute.
    fn watch(&mut self) -> Result<()> {
        let session = self.session.as_mut().context("not logged in")?;
        if session.role.as_ref().is_some_and(|r| r.kind == RoleKind::Reviewer) {
            let include_all = self.loaded.as_ref().is_some_and(|l| l.0 && l.1);
            let mut warnings = Vec::new();
            let scope = self.scope;
            self.assignments = self.read_mine(include_all, scope, true, &mut warnings)?;
            self.reviews_rev += 1;
            self.loaded = Some((include_all, true, chrono::Local::now(), warnings));
            self.after_read();
            return Ok(());
        }
        if !session.role.as_ref().is_some_and(|r| r.kind == RoleKind::Editor) {
            return Ok(());
        }
        let include_all = self.loaded.as_ref().is_some_and(|l| l.0 && !l.1);
        let papers = session.with_relogin(|s| s.load_papers(include_all))?;
        let mut reviews = Vec::new();
        for p in &papers {
            let old: Vec<Review> = self.reviews.iter().filter(|r| r.paper_id == p.id).cloned().collect();
            let same = self.papers.iter().any(|q| q.id == p.id && q.number == p.number && q.status == p.status && q.next_due == p.next_due && q.latest_decision == p.latest_decision);
            if same && !old.iter().any(Review::is_open) {
                reviews.extend(old);
                continue;
            }
            match session.with_relogin(|s| s.load_reviews_logged(p)) {
                Ok(rs) => reviews.extend(rs),
                Err(_) => reviews.extend(old),
            }
        }
        self.papers = papers;
        self.reviews = reviews;
        self.reviews_rev += 1;
        let warnings = self.loaded.take().map(|l| l.3).unwrap_or_default();
        self.loaded = Some((include_all, false, chrono::Local::now(), warnings));
        self.after_read();
        Ok(())
    }

    /// After a list is read: remember the reviews (track records), tell what
    /// changed (notifications), and keep the deadlines for the calendar file.
    fn after_read(&mut self) {
        let Some(s) = self.session.as_ref() else { return };
        let (Some(j), Some(role)) = (s.journal.as_ref(), s.role.as_ref()) else { return };
        let journal = if j.name.trim().is_empty() { j.code.clone() } else { j.name.trim().to_string() };
        let site = s.site().to_string();
        let today = chrono::Local::now().date_naive();
        let reviewer = role.kind == RoleKind::Reviewer;
        let deadlines = if reviewer {
            let mut names: HashMap<String, String> = s.journals.iter().map(|j| (j.code.clone(), j.name.trim().to_string())).collect();
            for a in self.assignments.iter().filter(|a| !a.venue.is_empty()) {
                names.insert(a.journal.clone(), a.venue.clone());
            }
            let mut a = crate::alerts::Alerts::load();
            for x in a.check_mine(&site, &self.assignments, &names, today) {
                scheduler::notify(scheduler::Notice::Mine, &x.subtitle, &x.text);
            }
            let _ = a.save();
            // Kept per site and journal, so the one-journal and all-journals lists agree.
            let mut d = crate::ics::Deadlines::load();
            let at = |a: &Assignment| if a.site.is_empty() { site.clone() } else { a.site.clone() };
            let mut places: Vec<(String, String)> = vec![(site.clone(), j.code.clone())];
            if self.scope != Scope::Journal {
                // Every journal of the sites read: those with no request of yours drop out.
                let mut read: Vec<String> = vec![site.clone()];
                for a in &self.assignments {
                    if !read.contains(&at(a)) {
                        read.push(at(a));
                    }
                }
                d.places.retain(|k, _| !(k.ends_with("|reviewer") && read.iter().any(|s| k.starts_with(&format!("{s}|")))));
                for a in &self.assignments {
                    let p = (at(a), a.journal.clone());
                    if !places.contains(&p) {
                        places.push(p);
                    }
                }
            }
            for (st, code) in places {
                let mine: Vec<Assignment> = self.assignments.iter().filter(|a| at(a) == st && a.journal.eq_ignore_ascii_case(&code)).cloned().collect();
                let name = mine.iter().find(|a| !a.venue.is_empty()).map(|a| a.venue.clone()).or_else(|| names.get(&code).cloned()).unwrap_or_else(|| code.clone());
                d.places.insert(format!("{st}|{code}|reviewer"), crate::ics::reviewer(&st, &mine, &name));
            }
            let _ = d.save();
            if creds::load_config().calendar_file {
                let _ = d.write();
            }
            return;
        } else {
            let mut h = crate::history::History::load();
            let arrived = h.observe(&site, &journal, &self.reviews, today);
            let _ = h.save();
            let mut a = crate::alerts::Alerts::load();
            for x in a.check(&site, &journal, &self.papers, &self.reviews, &arrived, today) {
                let kind = match x.kind {
                    crate::alerts::Kind::Received => scheduler::Notice::Received,
                    crate::alerts::Kind::Overdue => scheduler::Notice::Overdue,
                    crate::alerts::Kind::Ready => scheduler::Notice::Ready,
                };
                scheduler::notify(kind, &x.subtitle, &x.text);
            }
            let _ = a.save();
            crate::ics::editor(&site, &journal, &self.papers, &self.reviews)
        };
        let mut d = crate::ics::Deadlines::load();
        d.places.insert(format!("{site}|{journal}|{}", if reviewer { "reviewer" } else { "editor" }), deadlines);
        let _ = d.save();
        if creds::load_config().calendar_file {
            let _ = d.write();
        }
    }

    /// Check the site notes (sending those approved, with `approved`), then
    /// return to the workspace the user was in.
    /// Check (and send) the site notes of every site where they are on, each
    /// with its own login; `approved`: send those pending notes.
    fn run_notes(&mut self, approved: Option<&[String]>) -> Result<Vec<String>> {
        self.session.as_ref().context("not logged in")?;
        let n = Notes::load();
        let sites = match approved {
            Some(keys) => self.in_order(n.pending.iter().filter(|p| keys.contains(&p.key)).map(|p| p.site.clone())),
            None => self.in_order(n.journals.iter().map(|p| p.site.clone())),
        };
        let mut report = Vec::new();
        for site in sites {
            let got = self.with_site(&site, |session| {
                let (journal, role) = (session.journal.clone(), session.role.clone());
                let mut n = Notes::load();
                let lines = crate::notes::run(session, &mut n, approved);
                let back = session.restore(journal, role);
                (lines, back)
            });
            match got {
                Ok((lines, back)) => {
                    report.extend(lines.into_iter().map(|l| self.on_site(&site, l)));
                    if let Err(e) = back {
                        report.push(self.on_site(&site, format!("could not return to the workspace: {e:#}")));
                    }
                }
                Err(e) => {
                    let line = format!("site notes not checked: {e:#}");
                    crate::activity::add(&site, "", "", "problem", "", &line, false);
                    report.push(self.on_site(&site, line));
                }
            }
        }
        self.count_unthanked();
        Ok(report)
    }

    /// The site-note settings, for the settings window (with the current journal's choice).
    fn notes_state(&self, n: &Notes) -> Value {
        let site = self.session.as_ref().map(|s| s.site().to_string()).unwrap_or_default();
        let journal = self.session.as_ref().and_then(|s| s.journal.as_ref());
        let here = journal.and_then(|j| n.place(&site, &j.code)).is_some();
        json!({"thanks": n.thanks, "confirm": n.confirm, "remind": n.remind, "journals": n.journals, "here": here,
               "on_here": n.is_on(&site), "pending": n.pending, "no_journal": n.any_on() && n.journals.is_empty()})
    }

    /// Keep the reviews of a paper you reviewed (Settings → Accounts & data).
    fn keep_inspection(&self, review_id: &str, journal: &str, site: &str, i: &crate::model::Inspection) {
        if !crate::texts::on() {
            return;
        }
        let a = find_assignment(&self.assignments, review_id, journal, site).ok();
        let site = a.as_ref().map(|a| if a.site.is_empty() { self.main_site() } else { a.site.clone() }).unwrap_or_else(|| self.main_site());
        let journal = a.as_ref().map(|a| if a.venue.is_empty() { a.journal.clone() } else { a.venue.clone() }).unwrap_or_default();
        let (pid, number, title) = a.as_ref().map(|a| (a.submission_id.clone(), a.number.clone(), a.title.clone())).unwrap_or_default();
        let at = crate::texts::Place { site: &site, journal: &journal, paper_id: &pid, number: &number, title: &title };
        let mut t = crate::texts::Texts::load();
        t.inspection(&at, review_id, i);
        if let Err(e) = t.save() {
            eprintln!("shinsa: the reviews could not be kept: {e:#}");
        }
    }

    /// "Needs you today" (today.rs): the open list as it is now, then the
    /// newest stored copy of every other journal's and role's list.
    fn today_items(&self) -> Result<Value> {
        let cfg = creds::load_config();
        let d = &cfg.invite_defaults;
        let lim = crate::today::Limits { needed: d.needed.max(1) as usize, no_answer_days: if d.no_answer_days > 0 { d.no_answer_days as i64 } else { 7 } };
        let today = chrono::Local::now().date_naive();
        let scheduled: Vec<String> = self.store.schedules.iter().filter(|s| s.state == crate::scheduler::State::Active).map(|s| format!("{}|{}|{}", s.site, s.journal, s.paper_id)).collect();
        let sched_in = |site: &str, journal: &str| -> Vec<String> {
            let pre = format!("{site}|{journal}|");
            scheduled.iter().filter_map(|k| k.strip_prefix(&pre).map(String::from)).collect()
        };
        let names: HashMap<&str, &str> = SITES.iter().map(|(h, n)| (*h, *n)).collect();
        let mut out: Vec<Value> = Vec::new();
        let mut sources: Vec<Value> = Vec::new();
        let mut mine: Vec<crate::today::Item> = Vec::new();
        let push = |items: Vec<crate::today::Item>, at: &str, current: bool, out: &mut Vec<Value>| {
            for i in items {
                let mut v = json!(i);
                v["site_name"] = json!(names.get(i.site.as_str()).copied().unwrap_or(i.site.as_str()));
                v["at"] = json!(at);
                v["current"] = json!(current);
                out.push(v);
            }
        };
        let here = self.fold_key();
        let (site_now, journal_now) = here.split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or_default();
        let mut done_editor: Vec<String> = Vec::new();
        let mut mine_seen: Vec<String> = Vec::new();
        match &self.loaded {
            Some((_, false, at, _)) if !journal_now.is_empty() => {
                let items = crate::today::editor(&site_now, &journal_now, &self.papers, &self.reviews, &sched_in(&site_now, &journal_now), &lim, today);
                push(items, &at.format("%H:%M").to_string(), true, &mut out);
                sources.push(json!({"site": site_now, "journal": journal_now, "at": at.format("%H:%M").to_string(), "role": "editor", "current": true}));
                done_editor.push(here.clone());
            }
            Some((_, true, at, _)) => {
                for a in &self.assignments {
                    mine_seen.push(format!("{}|{}", a.site, a.review_id));
                }
                mine.extend(crate::today::mine(&self.assignments, today));
                sources.push(json!({"site": site_now, "journal": journal_now, "at": at.format("%H:%M").to_string(), "role": "reviewer", "current": true}));
            }
            _ => {}
        }
        // Stored lists: the newest per journal and role.
        let mut newest: BTreeMap<(String, String), (&String, &crate::sitecache::StoredList)> = BTreeMap::new();
        for (k, l) in self.cache.lists() {
            let parts: Vec<&str> = k.split('|').collect();
            if parts.len() < 4 {
                continue;
            }
            let id = (parts[0].to_string(), format!("{}|{}", parts[1], parts[3]));
            if newest.get(&id).is_none_or(|(_, x)| x.at < l.at) {
                newest.insert(id, (k, l));
            }
        }
        let mut lists: Vec<(&String, &crate::sitecache::StoredList)> = newest.into_values().collect();
        lists.sort_by(|a, b| b.1.at.cmp(&a.1.at));
        for (k, l) in lists {
            let fold = k.split('|').next().unwrap_or("");
            let (site, journal) = fold.split_once(' ').unwrap_or((fold, ""));
            let at = crate::sitecache::shown(&l.at);
            if l.listing.get("mode").and_then(Value::as_str) == Some("editor") {
                if done_editor.iter().any(|f| f == fold) || journal.is_empty() {
                    continue;
                }
                done_editor.push(fold.to_string());
                let papers: Vec<Paper> = serde_json::from_value(l.listing.get("papers").cloned().unwrap_or(json!([]))).unwrap_or_default();
                let reviews: Vec<Review> = serde_json::from_value(l.listing.get("reviews").cloned().unwrap_or(json!([]))).unwrap_or_default();
                push(crate::today::editor(site, journal, &papers, &reviews, &sched_in(site, journal), &lim, today), &at, false, &mut out);
                sources.push(json!({"site": site, "journal": journal, "at": at, "role": "editor", "current": false}));
            } else {
                let list: Vec<Assignment> = serde_json::from_value(l.listing.get("assignments").cloned().unwrap_or(json!([]))).unwrap_or_default();
                let fresh: Vec<Assignment> = list.into_iter().map(|mut a| { if a.site.is_empty() { a.site = site.to_string(); } a })
                    .filter(|a| !mine_seen.contains(&format!("{}|{}", a.site, a.review_id))).collect();
                if fresh.is_empty() {
                    continue;
                }
                mine_seen.extend(fresh.iter().map(|a| format!("{}|{}", a.site, a.review_id)));
                mine.extend(crate::today::mine(&fresh, today));
                sources.push(json!({"site": site, "journal": journal, "at": at, "role": "reviewer", "current": false}));
            }
        }
        push(mine, "", false, &mut out);
        out.sort_by(|a, b| {
            let rank = |v: &Value| ["ready", "overdue", "mine", "unanswered", "reviewers"].iter().position(|x| Some(*x) == v["kind"].as_str()).unwrap_or(9);
            rank(a).cmp(&rank(b)).then(a["since"].as_str().unwrap_or("9").cmp(b["since"].as_str().unwrap_or("9")))
        });
        let away = cfg.automation.away.filter(|[f, t]| (*f..=*t).contains(&today)).map(|[_, t]| t);
        Ok(json!({"items": out, "sources": sources, "away": away, "site": site_now, "journal": journal_now, "stored": self.cache.on()}))
    }

    /// Search what Shinsa keeps on this computer (never the sites): papers
    /// of the stored lists with their abstracts, keywords and reviewers, your
    /// own reviews, memos, reviewer marks and the activity log. Every word
    /// must appear.
    fn search_stored(&self, q: &str) -> Result<Value> {
        let words: Vec<String> = q.to_lowercase().split_whitespace().map(String::from).collect();
        if words.is_empty() || words.iter().all(|w| w.chars().count() < 2) {
            bail!("type at least two letters");
        }
        let hit = |hay: &str| { let h = hay.to_lowercase(); words.iter().all(|w| h.contains(w.as_str())) };
        // A few words of `text` around the first word found in it.
        let snip = |text: &str| -> String {
            let low = text.to_lowercase();
            let Some(at) = words.iter().filter_map(|w| low.find(w.as_str())).min() else { return String::new() };
            let chars: Vec<(usize, char)> = text.char_indices().collect();
            let i = chars.iter().position(|(b, _)| *b >= at).unwrap_or(0);
            let (a, b) = (i.saturating_sub(70), (i + 110).min(chars.len()));
            let mut out: String = chars[a..b].iter().map(|(_, c)| *c).collect();
            out = out.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("{}{out}{}", if a > 0 { "…" } else { "" }, if b < chars.len() { "…" } else { "" })
        };
        let names: HashMap<&str, &str> = SITES.iter().map(|(h, n)| (*h, *n)).collect();
        let site_name = |s: &str| names.get(s).copied().unwrap_or(s).to_string();
        let here = self.fold_key();
        let h = crate::history::History::load();
        let mut out: Vec<Value> = Vec::new();
        // Papers: the open list first, then the stored ones.
        let mut seen_papers: Vec<String> = Vec::new();
        let mut paper_sets: Vec<(String, Vec<Paper>, bool)> = Vec::new();
        if matches!(self.loaded, Some((_, false, _, _))) {
            paper_sets.push((here.clone(), self.papers.clone(), true));
        }
        for (k, l) in self.cache.lists() {
            if l.listing.get("mode").and_then(Value::as_str) == Some("editor") {
                let fold = k.split('|').next().unwrap_or("").to_string();
                let papers: Vec<Paper> = serde_json::from_value(l.listing.get("papers").cloned().unwrap_or(json!([]))).unwrap_or_default();
                paper_sets.push((fold, papers, false));
            }
        }
        for (fold, papers, current) in paper_sets {
            let (site, journal) = fold.split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or_default();
            for p in papers {
                let id = format!("{fold}|{}", p.id);
                if seen_papers.contains(&id) {
                    continue;
                }
                seen_papers.push(id.clone());
                let abs = self.cache.abstract_of(&id);
                let reviewers: Vec<String> = {
                    let pre = format!("{site}|{journal}|");
                    let mut v: Vec<String> = h.reviews.iter().filter(|(k, x)| k.starts_with(&pre) && (x.paper_id == p.id || x.from_submission == p.id) && !x.name.is_empty()).map(|(_, x)| x.name.clone()).collect();
                    v.sort();
                    v.dedup();
                    v
                };
                let fields = [("title", p.title.clone()), ("authors", p.authors.clone()), ("keywords", abs.map(|a| a.keywords.join("; ")).unwrap_or_default()),
                              ("abstract", abs.map(|a| a.text.clone()).unwrap_or_default()), ("reviewers", reviewers.join("; ")), ("status", p.status.clone())];
                let all = format!("{} {}", p.number, fields.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>().join(" "));
                if !hit(&all) {
                    continue;
                }
                let found = fields.iter().find(|(_, v)| words.iter().any(|w| v.to_lowercase().contains(w.as_str()))).map(|(k, v)| format!("{k}: {}", snip(v))).unwrap_or_default();
                out.push(json!({"kind": "paper", "site": site, "site_name": site_name(&site), "journal": journal, "paper_id": p.id, "number": p.number, "title": p.title,
                                "text": found, "current": current}));
            }
        }
        // Your own reviews (reviewer role).
        let mut mine_seen: Vec<String> = Vec::new();
        let mut mine_sets: Vec<(String, Vec<Assignment>)> = Vec::new();
        if matches!(self.loaded, Some((_, true, _, _))) {
            mine_sets.push((self.main_site(), self.assignments.clone()));
        }
        for (k, l) in self.cache.lists() {
            if l.listing.get("mode").and_then(Value::as_str) == Some("reviewer") {
                let site = k.split([' ', '|']).next().unwrap_or("").to_string();
                mine_sets.push((site, serde_json::from_value(l.listing.get("assignments").cloned().unwrap_or(json!([]))).unwrap_or_default()));
            }
        }
        for (site, list) in mine_sets {
            for a in list {
                let site = if a.site.is_empty() { site.clone() } else { a.site.clone() };
                let id = format!("{site}|{}", a.review_id);
                if mine_seen.contains(&id) || !hit(&format!("{} {} {} {}", a.number, a.title, a.authors, a.venue)) {
                    continue;
                }
                mine_seen.push(id);
                let journal = if a.venue.is_empty() { a.journal.clone() } else { a.venue.clone() };
                out.push(json!({"kind": "mine", "site": site, "site_name": site_name(&site), "journal": journal, "review_id": a.review_id, "number": a.number, "title": a.title,
                                "text": format!("your review: {}", a.status_raw)}));
            }
        }
        // Memos: "site|journal|paper|pin".
        for (k, m) in &crate::memos::Memos::load().list {
            let parts: Vec<&str> = k.split('|').collect();
            if parts.len() != 4 {
                continue;
            }
            let who = h.reviews.iter().find(|(hk, x)| hk.starts_with(&format!("{}|{}|", parts[0], parts[1])) && x.pin == parts[3]).map(|(_, x)| x.name.clone()).unwrap_or_default();
            if hit(&format!("{} {who} {}", m.text, parts[3])) {
                out.push(json!({"kind": "memo", "site": parts[0], "site_name": site_name(parts[0]), "journal": parts[1], "paper_id": parts[2], "pin": parts[3], "who": who,
                                "text": snip(&m.text), "date": m.date, "current": here == format!("{} {}", parts[0], parts[1])}));
            }
        }
        // Reviewer marks.
        for m in crate::marks::Marks::load().list.values() {
            if hit(&format!("{} {} {} {}", m.name, m.pin, m.tags.join(" "), m.note)) {
                out.push(json!({"kind": "mark", "site": m.site, "site_name": site_name(&m.site), "pin": m.pin, "who": m.name, "orcid": m.orcid,
                                "text": format!("{}{}", m.tags.join(", "), if m.note.is_empty() { String::new() } else { format!(" · {}", snip(&m.note)) }), "date": m.date}));
            }
        }
        // Reviews, letters and messages kept (Settings → Accounts & data).
        for k in crate::texts::Texts::load().items.values() {
            if hit(&format!("{} {} {} {} {}", k.number, k.title, k.who, k.label, k.text)) {
                let found = if words.iter().any(|w| k.text.to_lowercase().contains(w.as_str())) { snip(&k.text) } else { String::new() };
                out.push(json!({"kind": "text", "site": k.site, "site_name": site_name(&k.site), "journal": k.journal, "paper_id": k.paper_id, "number": k.number,
                                "title": k.label, "who": k.who, "text": found, "date": k.when, "review_id": k.review_id, "body": k.text,
                                "current": here == format!("{} {}", k.site, k.journal) && self.papers.iter().any(|p| p.id == k.paper_id)}));
            }
        }
        // What Shinsa sent by itself.
        for e in crate::activity::load().iter().rev() {
            if hit(&format!("{} {} {} {}", e.paper, e.who, e.kind, e.text)) {
                out.push(json!({"kind": "activity", "site": e.site, "site_name": site_name(&e.site), "journal": e.journal, "number": e.paper, "who": e.who,
                                "text": format!("{}: {}", e.kind, snip(&e.text)), "date": e.at}));
            }
        }
        let total = out.len();
        out.truncate(300);
        Ok(json!({"results": out, "total": total, "stored": self.cache.on(), "texts": crate::texts::on()}))
    }

    /// Everything the settings window shows.
    fn settings(&self) -> Value {
        let cfg = creds::load_config();
        let exe = std::env::current_exe().unwrap_or_default();
        json!({
            "auto_login": cfg.auto_login, "viewer": cfg.viewer, "dock": cfg.dock,
            "icon": crate::icons::name(&cfg.icon), "icons": crate::icons::ICONS.iter().map(|(n, l)| json!({"name": n, "label": l})).collect::<Vec<_>>(),
            "automation": cfg.automation, "notify": cfg.notify, "invite_defaults": cfg.invite_defaults,
            "message_defaults": cfg.message_defaults, "table": cfg.table,
            "open_at_login": creds::open_at_login(), "can_open_at_login": cfg!(windows) || exe.to_string_lossy().contains(".app/Contents/MacOS/"),
            "folder": creds::config_dir(), "notes": self.notes_state(&Notes::load()),
            "keep_site_copy": cfg.keeps_site_copy(), "site_copy_bytes": self.cache.size(),
            "check_updates": cfg.checks_updates(), "version": env!("CARGO_PKG_VERSION"), "hover": cfg.hover_items(),
            "keep_texts": cfg.keep_texts, "texts_bytes": crate::texts::size(),
        })
    }

    fn handle(&mut self, mut rq: Request) {
        let host_ok = rq.headers().iter().any(|h| {
            h.field.equiv("Host") && [format!("127.0.0.1:{}", self.port), format!("localhost:{}", self.port)].contains(&h.value.to_string())
        });
        if !host_ok {
            let _ = rq.respond(Response::from_string("Forbidden").with_status_code(403));
            return;
        }
        let url = rq.url().to_string();
        if *rq.method() == Method::Get && (url == "/" || url.starts_with("/?")) {
            let resp = if url.contains(&format!("t={}", self.token)) {
                html(INDEX.replace("__SHINSA_TOKEN__", &self.token))
            } else {
                Response::from_string("Open the link printed in the terminal window.").with_status_code(403)
            };
            let _ = rq.respond(resp);
            return;
        }
        if *rq.method() == Method::Get && (url == "/icon.png" || url.starts_with("/icon.png?")) {
            // ?n=NAME: one of the choices (the settings show them all); else the one chosen.
            let asked = url.split_once('?').and_then(|(_, q)| q.split('&').find_map(|kv| kv.strip_prefix("n="))).map(str::to_string);
            let png = crate::icons::png_small(&asked.unwrap_or_else(|| creds::load_config().icon));
            let resp = Response::from_data(png.to_vec())
                .with_header("Content-Type: image/png".parse::<Header>().unwrap())
                .with_header("Cache-Control: no-store".parse::<Header>().unwrap());
            let _ = rq.respond(resp);
            return;
        }
        if *rq.method() == Method::Get && url.starts_with("/file/") {
            let (path, query) = url.split_once('?').unwrap_or((&url, ""));
            let file = path[6..].parse::<usize>().ok().and_then(|i| self.files.get(i));
            let resp = match file {
                Some(f) if query.split('&').any(|kv| kv == format!("t={}", self.token)) => match std::fs::read(&f.path) {
                    Ok(bytes) => Response::from_data(bytes)
                        .with_header(Header::from_bytes("Content-Type", f.mime.as_bytes()).unwrap())
                        .with_header(Header::from_bytes("Content-Disposition", format!("inline; filename=\"{}\"", f.name.replace('"', "")).as_bytes()).unwrap())
                        .with_header("Cache-Control: no-store".parse::<Header>().unwrap()),
                    Err(_) => Response::from_string("The file is no longer there; open it again from Shinsa.").with_status_code(404),
                },
                _ => Response::from_string("Forbidden").with_status_code(403),
            };
            let _ = rq.respond(resp);
            return;
        }
        let authorized = rq.headers().iter().any(|h| h.field.equiv("X-Shinsa-Token") && h.value.as_str() == self.token);
        if !authorized || *rq.method() != Method::Post || !url.starts_with("/api/") {
            let _ = rq.respond(Response::from_string("Forbidden").with_status_code(403));
            return;
        }
        let mut body = String::new();
        let resp = match rq.as_reader().take(16 * 1024 * 1024).read_to_string(&mut body) {
            Err(e) => json!({"ok": false, "error": format!("bad request: {e}")}),
            Ok(_) => {
                let input: Value = serde_json::from_str(&body).unwrap_or(json!({}));
                match self.api(&url[5..], input) {
                    Ok(mut v) => {
                        v["ok"] = json!(true);
                        v
                    }
                    Err(e) => json!({"ok": false, "error": format!("{e:#}")}),
                }
            }
        };
        let _ = rq.respond(
            Response::from_string(resp.to_string())
                .with_header("Content-Type: application/json".parse::<Header>().unwrap())
                .with_header("Cache-Control: no-store".parse::<Header>().unwrap()),
        );
    }

    /// Names of an automatic-invitation list invited by hand (from the table or
    /// any invitation window): the list records them as invited today, so the
    /// schedule counts them as its own and never invites them again.
    fn mark_queued_invited(&mut self, paper: &Paper, results: &[crate::model::InviteResult]) {
        let Some(session) = self.session.as_ref() else { return };
        let (site, journal) = (session.site().to_string(), session.journal.as_ref().map(|j| j.code.clone()).unwrap_or_default());
        let today = chrono::Local::now().date_naive();
        let mut store = Store::load();
        let mut changed = false;
        for sch in store.schedules.iter_mut().filter(|x| x.site == site && x.journal == journal && same_id(&x.paper_id, &paper.id) && x.state != State::Done) {
            let mut names = Vec::new();
            for r in results.iter().filter(|r| r.ok) {
                if let Some(b) = sch.queue.iter_mut().find(|b| b.pin == r.pin && b.invited_on.is_none()) {
                    b.invited_on = Some(today);
                    b.skipped = None;
                    names.push(b.name.clone());
                }
            }
            if !names.is_empty() {
                sch.log.push(scheduler::LogLine { at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(), text: format!("Invited by hand: {}", names.join(", ")) });
                changed = true;
            }
        }
        if changed {
            if let Err(e) = store.save() {
                crate::activity::add(&site, &journal, &paper.number, "problem", "", &format!("could not record the invitations in the automatic invitations: {e:#}"), false);
            }
            self.store = store;
        }
    }

    /// The list as the page shows it (answer to "load").
    fn listing(&self, reviewer: bool, warnings: &[String]) -> Value {
        if reviewer {
            // "All sites": how far each other site is, and its problems once read.
            let mut warnings = warnings.to_vec();
            let mut sites = Vec::new();
            if self.scope == Scope::All {
                for (site, _) in self.other_sites() {
                    let reading = self.reading.contains(&site);
                    let r = self.rows.get(&site);
                    if let Some(r) = r.filter(|_| !reading) {
                        warnings.extend(r.warnings.iter().cloned());
                    }
                    sites.push(json!({"site": site, "name": site_name(&site), "reading": reading,
                                      "count": r.map(|r| r.list.len()), "at": r.map(|r| r.at.format("%H:%M").to_string()), "failed": r.is_some_and(|r| r.failed)}));
                }
            }
            return json!({"mode": "reviewer", "assignments": self.assignments, "warnings": warnings, "scope": self.scope.name(),
                          "sites": sites, "pending": !self.reading.is_empty()});
        }
        let folded = creds::load_config().folded.get(&self.fold_key()).cloned().unwrap_or_default();
        json!({"mode": "editor", "papers": self.papers, "reviews": self.reviews, "warnings": warnings, "folded": folded, "unthanked": self.unthanked})
    }

    fn api(&mut self, name: &str, input: Value) -> Result<Value> {
        let s = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        match name {
            "state" => Ok(self.state()),
            "ping" => {
                *PAGE_SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
                Ok(json!({}))
            }
            "page_seen" => Ok(json!({"seen": page_seen_within(Duration::from_secs(180))})),
            "login" => {
                let (id, mut pw) = (s("login_id"), s("password"));
                let site = Some(s("site")).filter(|x| !x.is_empty()).unwrap_or_else(|| SITES[0].0.to_string());
                if id.is_empty() {
                    bail!("enter your PIN, login alias or e-mail");
                }
                let account = creds::account(&site, &id);
                let saved = pw.is_empty();
                if saved {
                    pw = creds::get_password(&account).context("enter your password (none is saved for this login)")?;
                }
                let viewer = input.get("viewer").and_then(Value::as_bool).unwrap_or(false);
                let mut session = Session::new(self.trace.clone(), viewer)?.for_site(&site)?;
                session.login(&id, &pw)?;
                let mut cfg = creds::load_config();
                cfg.set_login(&site, &id);
                cfg.viewer = viewer;
                creds::save_config(&cfg)?;
                // A password that cannot be saved (no keyring running on Linux, …)
                // does not undo the login: the page says so.
                let mut warning = None;
                if !saved && input.get("remember").and_then(Value::as_bool).unwrap_or(false) {
                    if let Err(e) = creds::set_password(&account, &pw) {
                        warning = Some(format!("Logged in, but the password could not be saved: {e:#}"));
                    }
                }
                // The site open before stays logged in beside (Site menu); a login
                // on the same site replaces the one before.
                if let Some(mut old) = self.session.take() {
                    if old.site() == site {
                        old.logout();
                    } else {
                        self.session = Some(old);
                        self.park_current();
                    }
                }
                if let Some(mut o) = self.parked.remove(&site).and_then(|p| p.session) {
                    o.logout();
                }
                self.session = Some(session);
                self.papers.clear();
                self.loaded = None;
                self.reviews.clear();
                self.last_check = None;
                self.unthanked = None;
                self.last_count = None;
                self.cands.clear();
                self.people.clear();
                self.archives.clear();
                self.dates.clear();
                let mut st = self.state();
                if let (Some(w), Some(o)) = (warning, st.as_object_mut()) {
                    o.insert("warning".into(), json!(w));
                }
                Ok(st)
            }
            "switch_site" => {
                let site = s("site");
                if !SITES.iter().any(|(h, _)| *h == site) {
                    bail!("unknown site {site}");
                }
                if self.session.is_none() {
                    bail!("not logged in");
                }
                if self.main_site() == site {
                    return Ok(self.state());
                }
                self.wait_for(&site);
                if !self.parked.get(&site).is_some_and(|p| p.session.is_some()) {
                    let login = creds::load_config().login_for(&site).unwrap_or_default();
                    let Some(pw) = Some(&login).filter(|l| !l.is_empty()).and_then(|l| saved_password(&site, l)) else {
                        // The page asks for the password (the site open stays as it is).
                        let mut st = self.state();
                        st["need_login"] = json!(site);
                        return Ok(st);
                    };
                    let viewer = self.session.as_ref().is_some_and(|s| s.viewer());
                    let mut session = Session::new(self.trace.clone(), viewer)?.for_site(&site)?;
                    if let Err(e) = session.login(&login, &pw) {
                        self.failed.insert(site.clone(), format!("{e:#}"));
                        return Err(e);
                    }
                    self.failed.remove(&site);
                    self.parked.entry(site.clone()).or_default().session = Some(session);
                }
                self.park_current();
                let p = self.parked.remove(&site).context("no login")?;
                let mut session = p.session.context("no login")?;
                if p.loaded.is_none() {
                    // Only read in the background so far: open the journal and role last used there.
                    session.forget_place();
                }
                self.session = Some(session);
                self.papers = p.papers;
                self.reviews = p.reviews;
                self.assignments = p.assignments;
                self.loaded = p.loaded;
                self.scope = p.scope;
                self.unthanked = p.unthanked;
                let mut cfg = creds::load_config();
                cfg.site = Some(site);
                creds::save_config(&cfg)?;
                Ok(self.state())
            }
            "tag_details" => {
                let tag = s("tag_id");
                let session = self.session.as_mut().context("not logged in")?;
                Ok(json!(session.with_relogin(|x| x.tag_details(&tag))?))
            }
            "tag_save" | "tag_delete" => {
                let (pid, tag) = (s("paper_id"), s("tag_id"));
                let paper = self.paper(&pid)?;
                let include_all = self.loaded.as_ref().is_some_and(|l| l.0 && !l.1);
                let session = self.session.as_mut().context("not logged in")?;
                if !session.role.as_ref().is_some_and(|r| r.kind == RoleKind::Editor) {
                    bail!("tags are on the editor's workspace");
                }
                // Only your own tags ("My eyes only") are changed or deleted from Shinsa.
                if !tag.is_empty() {
                    if !paper.tags.iter().any(|t| t.id == tag) {
                        bail!("this tag is not on the paper; reload the list");
                    }
                    let d = session.with_relogin(|x| x.tag_details(&tag))?;
                    if !d.private {
                        bail!("this tag is seen by others too ({}); change it on PaperPlaza", d.scope);
                    }
                }
                let label = s("label");
                if name == "tag_delete" {
                    session.with_relogin(|x| x.delete_tag(&tag))?;
                } else {
                    let tid = Some(tag.as_str()).filter(|t| !t.is_empty());
                    session.with_relogin(|x| x.save_tag(&paper.id, tid, &s("colour"), &label, &s("memo")))?;
                }
                // Checked on the list read again.
                let papers = session.with_relogin(|x| x.load_papers(include_all))?;
                let now = papers.iter().find(|p| p.id == paper.id).map(|p| p.tags.clone()).unwrap_or_default();
                self.papers = papers;
                self.reviews_rev += 1;
                let gone = !now.iter().any(|t| t.id == tag);
                let with_label = |ts: &[crate::model::Tag]| ts.iter().filter(|t| t.label == label.trim()).count();
                let ok = if name == "tag_delete" {
                    gone
                } else if tag.is_empty() {
                    with_label(&now) > with_label(&paper.tags)
                } else {
                    // Changed in place, or replaced by a new tag (as the site's page does).
                    now.iter().any(|t| t.label == label.trim() && (t.id == tag || gone))
                };
                if !ok {
                    bail!("PaperPlaza's list does not show the change; look on the site");
                }
                Ok(json!({"papers": self.papers, "reviews_rev": self.reviews_rev}))
            }
            "test_logins" => {
                let session = self.session.as_ref().context("not logged in")?;
                let (site, (login, pw)) = (session.site().to_string(), session.credentials());
                let lines = crate::papercept::probe_parallel(&site, &login, &pw, self.trace.clone())?;
                Ok(json!({"site": site_name(&site), "lines": lines}))
            }
            "journal" => {
                let code = s("code");
                self.session_mut()?.with_relogin(|x| x.enter_journal(&code))?;
                let site = self.main_site();
                let mut cfg = creds::load_config();
                let role = cfg.place_for(&site).role_label;
                cfg.set_place(&site, Some(code), role);
                creds::save_config(&cfg)?;
                self.papers.clear();
                self.loaded = None;
                self.reviews.clear();
                self.unthanked = None;
                Ok(self.state())
            }
            "role" => {
                let cmd = s("command");
                let session = self.session_mut()?;
                session.with_relogin(|x| x.enter_role(&cmd))?;
                let label = session.role.as_ref().map(|r| r.label.clone());
                let site = session.site().to_string();
                let mut cfg = creds::load_config();
                cfg.set_place(&site, None, label);
                creds::save_config(&cfg)?;
                self.papers.clear();
                self.loaded = None;
                self.reviews.clear();
                self.plans.clear();
                self.unthanked = None;
                self.entered = Some(Instant::now());
                Ok(self.state())
            }
            "load" => {
                let include_all = input.get("include_all").and_then(Value::as_bool).unwrap_or(false);
                let cached = input.get("cached").and_then(Value::as_bool).unwrap_or(false);
                if !cached {
                    self.session_mut()?.with_relogin(|x| x.resume())?;
                }
                let reviewer = self.session.as_ref().context("not logged in")?.role.as_ref().is_some_and(|r| r.kind == RoleKind::Reviewer);
                // Another scope of the reviewer list: this site's rows already read serve again.
                let scope = Scope::parse(&input);
                let main = self.main_site();
                let known = self.rows.get(&main).filter(|r| r.include_all == include_all && !r.failed).map(|r| (r.list.clone(), r.at));
                if cached && reviewer && scope != Scope::Journal && scope != self.scope && self.loaded.is_some() {
                    if let Some((mut list, at)) = known {
                        let mut warnings = Vec::new();
                        self.scope = scope;
                        if scope == Scope::All {
                            self.start_others(include_all, false, &mut warnings);
                            list.extend(self.other_rows());
                        }
                        self.assignments = list;
                        self.loaded = Some((include_all, true, at, warnings));
                    }
                }
                // A second tab: the list already read, without asking PaperPlaza again.
                if cached {
                    return Ok(match &self.loaded {
                        Some((all, rev, at, warnings)) if *all == include_all && *rev == reviewer
                            && (!reviewer || Scope::parse(&input) == self.scope) => {
                            let as_of = if at.date_naive() == chrono::Local::now().date_naive() { at.format("%H:%M") } else { at.format("%-d %b %H:%M") };
                            let mut v = self.listing(reviewer, warnings);
                            v["cached"] = json!(true);
                            v["as_of"] = json!(as_of.to_string());
                            v
                        }
                        _ => json!({"cached": false}),
                    });
                }
                self.dates.clear();
                let mut warnings = Vec::new();
                if reviewer {
                    let scope = Scope::parse(&input);
                    let refresh = input.get("refresh").and_then(Value::as_bool).unwrap_or(false);
                    self.scope = scope;
                    let assignments = self.read_mine(include_all, scope, refresh, &mut warnings)?;
                    self.unthanked = None;
                    self.papers.clear();
                    self.reviews.clear();
                    self.assignments = assignments;
                } else {
                    let session = self.session.as_mut().context("not logged in")?;
                    let papers = session.with_relogin(|s| s.load_papers(include_all))?;
                    let mut reviews = Vec::new();
                    for p in &papers {
                        match session.with_relogin(|s| s.load_reviews_logged(p)) {
                            Ok(rs) => reviews.extend(rs),
                            Err(e) => warnings.push(format!("{}: could not read the reviews ({e:#})", p.number)),
                        }
                    }
                    self.papers = papers;
                    self.reviews = reviews;
                    self.assignments.clear();
                    self.count_unthanked();
                }
                self.entered = None;
                self.last_watch = Some(Instant::now());
                self.after_read();
                let v = self.listing(reviewer, &warnings);
                self.loaded = Some((include_all, reviewer, chrono::Local::now(), warnings));
                self.store_listing();
                Ok(v)
            }
            // The copy of this list kept on this computer, shown while it is read
            // again (nothing is read from the site, nothing can be sent from it).
            "stored_list" => {
                let include_all = input.get("include_all").and_then(Value::as_bool).unwrap_or(false);
                let reviewer = self.session.as_ref().context("not logged in")?.role.as_ref().is_some_and(|r| r.kind == RoleKind::Reviewer);
                let was = self.scope;
                if reviewer {
                    self.scope = Scope::parse(&input);
                }
                let key = self.list_key(include_all, reviewer);
                self.scope = was;
                Ok(match self.cache.list(&key) {
                    Some(l) => json!({"stored": true, "at": crate::sitecache::shown(&l.at), "listing": l.listing}),
                    None => json!({"stored": false}),
                })
            }
            "texts_forget" => {
                crate::texts::forget()?;
                Ok(self.settings())
            }
            "site_copy_forget" => {
                self.cache.forget()?;
                Ok(self.settings())
            }
            "plan" => {
                if self.session.as_ref().is_some_and(Session::viewer) {
                    bail!("viewer mode: nothing can be sent or changed. Log out and log in without viewer mode to do this.");
                }
                self.plan(serde_json::from_value(input)?)
            }
            "review_text" => {
                let id = s("review_id");
                let r = self.reviews.iter().find(|r| r.review_id == id).cloned().with_context(|| format!("unknown review {id}; reload the list"))?;
                let session = self.session.as_mut().context("not logged in")?;
                let text = session.with_relogin(|x| x.review_text(&r))?;
                if crate::texts::on() {
                    let (site, journal) = self.fold_key().split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or_default();
                    let p = self.paper(&r.paper_id).ok();
                    let at = crate::texts::Place { site: &site, journal: &journal, paper_id: &r.paper_id, number: p.as_ref().map_or(&r.paper_id, |p| &p.number), title: p.as_ref().map_or("", |p| &p.title) };
                    let mut t = crate::texts::Texts::load();
                    t.review(&at, &r.version, &text);
                    if let Err(e) = t.save() {
                        eprintln!("shinsa: the review could not be kept: {e:#}");
                    }
                }
                Ok(json!({"review": text}))
            }
            "inspect" => {
                let id = s("review_id");
                let (journal, site) = find_assignment(&self.assignments, &id, &s("journal"), &s("site")).map(|a| (a.journal, a.site)).unwrap_or_default();
                let session = self.session_for(&site)?;
                let inspection = in_reviewer_journal(session, &journal, |x| x.inspect_reviews(&id))?;
                self.keep_inspection(&id, &s("journal"), &s("site"), &inspection);
                Ok(json!({"inspection": inspection}))
            }
            "fill" => {
                let id = s("review_id");
                let r = self.reviews.iter().find(|r| r.review_id == id).cloned().with_context(|| format!("unknown review {id}; reload the list"))?;
                let (subject, message) = self.fill_for(&r, &s("subject"), &s("message"))?;
                Ok(json!({"subject": subject, "message": message}))
            }
            "refresh_paper" => {
                self.refresh_paper(&s("paper_id"))?;
                Ok(json!({"reviews": self.reviews, "reviews_rev": self.reviews_rev}))
            }
            "progress" => {
                // The other sites' rows, as the background reads end.
                self.drain();
                let reviewer = self.session.as_ref().and_then(|s| s.role.as_ref()).is_some_and(|r| r.kind == RoleKind::Reviewer);
                let warnings = self.loaded.as_ref().map(|l| l.3.clone()).unwrap_or_default();
                let v = self.listing(reviewer, &warnings);
                if v["pending"] == json!(false) && self.cache.on() {
                    let key = self.list_key(self.loaded.as_ref().is_some_and(|l| l.0), reviewer);
                    let stored = self.cache.list(&key).map(|l| l.listing["assignments"].clone());
                    if stored.as_ref() != Some(&v["assignments"]) {
                        self.store_listing();
                    }
                }
                Ok(v)
            }
            "snapshot" => {
                // What the main window shows, for the other windows (nothing is read from the site).
                let reviewer = self.session.as_ref().and_then(|s| s.role.as_ref()).is_some_and(|r| r.kind == RoleKind::Reviewer);
                let folded = creds::load_config().folded.get(&self.fold_key()).cloned().unwrap_or_default();
                Ok(json!({"mode": if reviewer { "reviewer" } else { "editor" }, "papers": self.papers, "reviews": self.reviews,
                          "assignments": self.assignments, "folded": folded}))
            }
            "file" => {
                let (kind, cmd) = (s("kind"), s("command"));
                let session = self.session.as_mut().context("not logged in")?;
                let (d, fallback) = match kind.as_str() {
                    "manuscript" => {
                        let paper = self.papers.iter().find(|p| same_id(&p.id, &s("paper_id"))).cloned().context("this paper is not loaded; reload the list")?;
                        (session.with_relogin(|x| x.manuscript(&paper))?, paper.number.clone())
                    }
                    "review" => {
                        let id = s("review_id");
                        let r = self.reviews.iter().find(|r| r.review_id == id).cloned().with_context(|| format!("unknown review {id}; reload the list"))?;
                        (session.with_relogin(|x| x.review_attachment(&r, &cmd))?, format!("{} review {}", r.paper_id, r.review_id))
                    }
                    "submission" => {
                        let a = find_assignment(&self.assignments, &s("review_id"), &s("journal"), &s("site"))?;
                        let session = self.session_for(&a.site)?;
                        (in_reviewer_journal(session, &a.journal, |x| x.submission_file(&a.details_cmd, &cmd))?, format!("{} {}", a.number, s("label")))
                    }
                    "invitation" => {
                        let a = find_assignment(&self.assignments, &s("review_id"), &s("journal"), &s("site"))?;
                        let session = self.session_for(&a.site)?;
                        (in_reviewer_journal(session, &a.journal, |x| x.invitation_manuscript(&a.review_id))?, format!("{} manuscript", a.number))
                    }
                    "paper" => {
                        // A file of a submission's Files page (listed, or opened with "Go to").
                        let id = s("paper_id");
                        let listed = self.papers.iter().find(|p| same_id(&p.id, &id)).cloned();
                        (session.with_relogin(|x| x.paper_file(&id, listed.as_ref(), &cmd))?, format!("{id} {}", s("label")))
                    }
                    other => bail!("unknown kind of file '{other}'"),
                };
                let id = self.keep_file(d, &fallback, &cmd)?;
                let f = &self.files[id];
                Ok(json!({"id": id, "name": f.name, "path": f.path, "url": format!("/file/{id}?t={}", self.token)}))
            }
            // The files of every version of a submission (Submissions menu → Files).
            "paper_files" => {
                let id = s("paper_id");
                if id.is_empty() {
                    bail!("no paper given");
                }
                let listed = self.papers.iter().find(|p| same_id(&p.id, &id)).cloned();
                let session = self.session.as_mut().context("not logged in")?;
                Ok(json!({"files": session.with_relogin(|x| x.paper_files(&id, listed.as_ref()))?}))
            }
            "submission_files" => {
                let a = find_assignment(&self.assignments, &s("review_id"), &s("journal"), &s("site"))?;
                if a.details_cmd.is_empty() {
                    bail!("the workspace shows no link to the files of {}", a.number);
                }
                let session = self.session_for(&a.site)?;
                Ok(json!({"files": in_reviewer_journal(session, &a.journal, |x| x.submission_files(&a.details_cmd))?}))
            }
            // Reviewer: an invitation to accept or decline, and the answer.
            "invitation" => {
                let a = find_assignment(&self.assignments, &s("review_id"), &s("journal"), &s("site"))?;
                let session = self.session_for(&a.site)?;
                Ok(json!({"invitation": in_reviewer_journal(session, &a.journal, |x| x.invitation(&a.review_id))?}))
            }
            "invitation_answer" => {
                let a = find_assignment(&self.assignments, &s("review_id"), &s("journal"), &s("site"))?;
                let accept = input.get("accept").and_then(Value::as_bool).context("accept or decline?")?;
                let note = s("note");
                // Conferences: the confidentiality agreement, ticked in Shinsa's window.
                let agreed = input.get("agreed").and_then(Value::as_bool).unwrap_or(false);
                let session = self.session_for(&a.site)?;
                in_reviewer_journal(session, &a.journal, |x| x.answer_invitation(&a.review_id, accept, &note, agreed))?;
                Ok(json!({"ok": true}))
            }
            // Conferences: a review's delegate page; looking up and checking only read.
            "delegate" => {
                let a = find_assignment(&self.assignments, &s("review_id"), &s("journal"), &s("site"))?;
                let (action, name, pin) = (s("action"), s("name"), s("pin"));
                let session = self.session_for(&a.site)?;
                let d = in_reviewer_journal(session, &a.journal, |x| match action.as_str() {
                    "lookup" => x.delegate_lookup(&a.review_id, &name),
                    "check" => x.delegate_check(&a.review_id, &pin),
                    _ => x.delegate_page(&a.review_id),
                })?;
                Ok(json!({"delegate": d}))
            }
            // Saving a delegate (nothing is sent to them) or removing one.
            "delegate_change" => {
                let a = find_assignment(&self.assignments, &s("review_id"), &s("journal"), &s("site"))?;
                let (action, pin) = (s("action"), s("pin"));
                let session = self.session_for(&a.site)?;
                let d = in_reviewer_journal(session, &a.journal, |x| match action.as_str() {
                    "save" => x.delegate_save(&a.review_id, &pin),
                    "delete" => x.delegate_delete(&a.review_id),
                    _ => bail!("unknown delegate action '{action}'"),
                })?;
                Ok(json!({"delegate": d}))
            }
            // Reviewer: the review form, and saving or submitting it.
            "review_form" => {
                let a = find_assignment(&self.assignments, &s("review_id"), &s("journal"), &s("site"))?;
                let session = self.session_for(&a.site)?;
                Ok(json!({"form": in_reviewer_journal(session, &a.journal, |x| x.review_form(&a.review_id))?}))
            }
            "review_save" => {
                let a = find_assignment(&self.assignments, &s("review_id"), &s("journal"), &s("site"))?;
                let values: std::collections::BTreeMap<String, String> = serde_json::from_value(input.get("values").cloned().unwrap_or(json!({})))?;
                let submit = input.get("submit").and_then(Value::as_bool).unwrap_or(false);
                let copy_me = input.get("copy_me").and_then(Value::as_bool).unwrap_or(false);
                let attachment = match (s("attachment_name"), s("attachment_b64")) {
                    (n, b) if !n.is_empty() && !b.is_empty() => {
                        let bytes = base64::engine::general_purpose::STANDARD.decode(b.as_bytes()).context("the attachment could not be read")?;
                        if bytes.len() > MAX_ATTACHMENT {
                            bail!("the attachment is larger than 5 MB");
                        }
                        Some((n, bytes))
                    }
                    _ => None,
                };
                let session = self.session.as_mut().context("not logged in")?;
                in_reviewer_journal(session, &a.journal, |x| x.save_review(&a.review_id, &values, attachment.as_ref().map(|(n, b)| (n.as_str(), b.as_slice())), copy_me, submit))?;
                Ok(json!({"ok": true}))
            }
            // A paper you review or reviewed: your requests for it (all its
            // versions) and what "Inspect the reviews" shows of the versions you reviewed.
            "my_history" => {
                let a = find_assignment(&self.assignments, &s("review_id"), &s("journal"), &s("site"))?;
                let session = self.session_for(&a.site)?;
                let (mine, inspection) = in_reviewer_journal(session, &a.journal, |x| {
                    let all = x.load_assignments(true)?;
                    let mut mine: Vec<Assignment> = all.into_iter().filter(|b| same_id(&b.submission_id, &a.submission_id) || b.review_id == a.review_id).collect();
                    mine.sort_by_key(|b| std::cmp::Reverse(b.version.parse::<u32>().unwrap_or(0)));
                    let inspection = match mine.iter().find(|b| b.can_inspect) {
                        Some(b) => Some(x.inspect_reviews(&b.review_id)?),
                        None => None,
                    };
                    Ok((mine, inspection))
                })?;
                if let (Some(i), Some(b)) = (&inspection, mine.iter().find(|b| b.can_inspect)) {
                    self.keep_inspection(&b.review_id, &a.journal, &a.site, i);
                }
                Ok(json!({"mine": mine, "inspection": inspection}))
            }
            "reveal" => {
                let i = input.get("id").and_then(Value::as_u64).unwrap_or(u64::MAX) as usize;
                let f = self.files.get(i).cloned().context("that file is no longer known; open it again")?;
                reveal(&f.path, &s("how"))
            }
            "save_download" => {
                // CSV export: the app windows cannot save a page's download themselves.
                let path = unique_download(&s("name"))?;
                std::fs::write(&path, s("text"))?;
                reveal(&path, "finder")
            }
            "templates" => {
                let t = Templates::load();
                let placeholders: Vec<Value> = templates::PLACEHOLDERS.iter().map(|(p, d)| json!({"name": p, "about": d})).collect();
                Ok(json!({"signature": t.signature, "list": t.list, "defaults": Templates::defaults().list, "placeholders": placeholders}))
            }
            "templates_save" => {
                let t: Templates = serde_json::from_value(json!({"signature": input.get("signature").cloned().unwrap_or(json!("")), "list": input.get("list").cloned().unwrap_or(json!([]))}))?;
                t.save()?;
                Ok(json!({"signature": t.signature, "list": t.list}))
            }
            // Private memos on the reviews of the open journal.
            "memos" => Ok(json!({"memos": crate::memos::Memos::load().of(&self.memo_place()?)})),
            "memo_save" => {
                let place = self.memo_place()?;
                let mut m = crate::memos::Memos::load();
                m.set(&place, &s("paper_id"), &s("pin"), &s("text"), &chrono::Local::now().format("%Y-%m-%d").to_string())?;
                m.save()?;
                Ok(json!({"memos": m.of(&place)}))
            }
            // Reviewer marks (marks.rs): your tags and notes on reviewers.
            "marks" => {
                let site = self.session.as_ref().map(|s| s.site().to_string()).unwrap_or_default();
                Ok(marks_json(&crate::marks::Marks::load(), &site))
            }
            "mark_save" => {
                let current = self.session.as_ref().map(|s| s.site().to_string()).unwrap_or_default();
                let site = if s("site").is_empty() { current } else { s("site") };
                let pin = s("pin");
                // The ORCID, when a Reviewers list read on this site showed it.
                let orcid = if s("orcid").is_empty() && self.session.as_ref().is_some_and(|x| x.site() == site) {
                    self.cands.values().flat_map(|(_, all)| all).find(|c| c.pin == pin && !c.orcid.is_empty()).map(|c| c.orcid.clone()).unwrap_or_default()
                } else {
                    s("orcid")
                };
                let tags: Vec<String> = input.get("tags").and_then(Value::as_array).map(|a| a.iter().filter_map(|t| t.as_str().map(String::from)).collect()).unwrap_or_default();
                let mut m = crate::marks::Marks::load();
                m.set(&site, &pin, &s("name"), &orcid, &tags, &s("note"), &chrono::Local::now().format("%Y-%m-%d").to_string())?;
                // Other PINs with this ORCID, in the lists already read on this site.
                if let Some(site_now) = self.session.as_ref().map(|x| x.site().to_string()) {
                    for (_, all) in self.cands.values() {
                        m.learn(&site_now, all);
                    }
                }
                m.save()?;
                Ok(marks_json(&m, &self.session.as_ref().map(|s| s.site().to_string()).unwrap_or_default()))
            }
            // Possible duplicate PINs (same ORCID or e-mail on one site), from
            // the Reviewers lists read and stored.
            "duplicates" => {
                let marks = crate::marks::Marks::load();
                let site_now = self.main_site();
                let mut people: Vec<(String, &Candidate)> = self.cache.people_seen();
                people.extend(self.cands.values().flat_map(|(_, all)| all.iter().map(|c| (site_now.clone(), c))));
                people.extend(self.people.values().map(|c| (site_now.clone(), c)));
                let flat: Vec<(String, String, String, String)> = people.iter().map(|(s, c)| (s.clone(), c.pin.clone(), c.name.clone(), c.email.clone())).collect();
                let who = |site: &str, pin: &str| people.iter().find(|(s, c)| s == site && c.pin == pin).map(|(_, c)| json!({"name": c.name, "affiliation": c.affiliation}))
                    .or_else(|| marks.list.get(&crate::marks::key(site, pin)).map(|m| json!({"name": m.name, "affiliation": ""}))).unwrap_or(json!({"name": "", "affiliation": ""}));
                let names: HashMap<&str, &str> = SITES.iter().map(|(h, n)| (*h, *n)).collect();
                let list: Vec<Value> = marks.duplicates(&flat).into_iter().map(|(site, a, b, why)| json!({"site": site, "site_name": names.get(site.as_str()).copied().unwrap_or(site.as_str()),
                    "a": a, "b": b, "a_who": who(&site, &a), "b_who": who(&site, &b), "why": why})).collect();
                Ok(json!({"list": list}))
            }
            "mark_same" => {
                let same = input.get("same").and_then(Value::as_bool).unwrap_or(false);
                let mut m = crate::marks::Marks::load();
                m.set_same(&s("site"), &s("main"), &s("other"), same, &chrono::Local::now().format("%Y-%m-%d").to_string())?;
                m.save()?;
                Ok(marks_json(&m, &self.main_site()))
            }
            "mark_tags_save" => {
                let list = input.get("tags").and_then(Value::as_array).context("no tags given")?;
                let mut tags = Vec::new();
                for t in list {
                    let g = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                    tags.push((g("old"), crate::marks::Tag { name: g("name"), block: t.get("block").and_then(Value::as_bool).unwrap_or(false), colour: g("colour"),
                                                                   rank: t.get("rank").and_then(Value::as_i64).map(|x| x.clamp(-1, 1) as i8) }));
                }
                let mut m = crate::marks::Marks::load();
                m.set_tags(&tags)?;
                m.save()?;
                Ok(marks_json(&m, &self.session.as_ref().map(|s| s.site().to_string()).unwrap_or_default()))
            }
            "decision_templates" => {
                let placeholders: Vec<Value> = templates::DECISION_PLACEHOLDERS.iter().map(|(p, d)| json!({"name": p, "about": d})).collect();
                Ok(json!({"list": templates::DecisionTemplates::load().list, "defaults": templates::DecisionTemplates::defaults().list, "placeholders": placeholders,
                          "signature": Templates::load().signature}))
            }
            "decision_templates_save" => {
                let t: templates::DecisionTemplates = serde_json::from_value(json!({"list": input.get("list").cloned().unwrap_or(json!([]))}))?;
                t.save()?;
                Ok(json!({"list": t.list}))
            }
            // The paper's decision page; drafts only (executing stays on PaperPlaza).
            "decision" => {
                let paper = self.paper(&s("paper_id"))?;
                let session = self.session.as_mut().context("not logged in")?;
                let d = session.with_relogin(|x| x.load_decision(&paper))?;
                Ok(json!({"page": d}))
            }
            // The paper's history: its Archive (decisions, drafts with the
            // notes exchanged with the senior editor, e-mails, messages), and
            // that of the earlier submissions its reviews come from.
            "archive" => {
                let paper = self.paper(&s("paper_id"))?;
                let fresh = input.get("refresh").and_then(Value::as_bool).unwrap_or(false);
                // Earlier submissions: from the paper's details ("Previous
                // submission ID", followed back), and those its reviews come from.
                let mut ids = vec![paper.id.clone()];
                let add = |ids: &mut Vec<String>, id: &str| {
                    if !id.is_empty() && !ids.iter().any(|i| same_id(i, id)) {
                        ids.push(id.to_string());
                    }
                };
                let session = self.session.as_mut().context("not logged in")?;
                match session.with_relogin(|x| x.previous_submissions(&paper)) {
                    Ok(prev) => prev.iter().for_each(|id| add(&mut ids, id)),
                    Err(e) if e.downcast_ref::<crate::papercept::SessionExpired>().is_some() => return Err(e),
                    Err(_) => {}
                }
                for r in self.reviews.iter().filter(|r| same_id(&r.paper_id, &paper.id)) {
                    add(&mut ids, &r.from_submission);
                }
                let mut sections = Vec::new();
                for id in ids {
                    let listed = self.paper(&id).ok();
                    let key = listed.as_ref().map(|p| p.id.clone()).unwrap_or_else(|| id.clone());
                    if fresh || !self.archives.contains_key(&key) {
                        let session = self.session.as_mut().context("not logged in")?;
                        match session.with_relogin(|x| x.load_archive(&key, listed.as_ref())) {
                            Ok(items) => {
                                self.archives.insert(key.clone(), items);
                            }
                            Err(e) if !same_id(&id, &paper.id) => {
                                sections.push(json!({"paper_id": id, "items": [], "error": e.to_string()}));
                                continue;
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    let number = listed.as_ref().map(|p| p.number.clone()).unwrap_or_else(|| key.clone());
                    if crate::texts::on() {
                        let (site, journal) = self.fold_key().split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or_default();
                        let at = crate::texts::Place { site: &site, journal: &journal, paper_id: &key, number: &number, title: listed.as_ref().map_or(paper.title.as_str(), |p| p.title.as_str()) };
                        let mut t = crate::texts::Texts::load();
                        t.archive(&at, &self.archives[&key]);
                        if let Err(e) = t.save() {
                            eprintln!("shinsa: the archive could not be kept: {e:#}");
                        }
                    }
                    sections.push(json!({"paper_id": key, "number": number, "items": self.archives[&key]}));
                }
                Ok(json!({"sections": sections}))
            }
            "decision_letter" => {
                let paper = self.paper(&s("paper_id"))?;
                let letter = s("letter");
                let session = self.session.as_mut().context("not logged in")?;
                let cover = session.with_relogin(|x| x.load_form_letter(&paper, &letter))?;
                Ok(json!({"cover": cover}))
            }
            "decision_save" => {
                let paper = self.paper(&s("paper_id"))?;
                let draft: crate::model::DecisionDraft = serde_json::from_value(input.get("draft").cloned().context("no draft given")?)?;
                let confirmed = input.get("confirmed").and_then(Value::as_bool).unwrap_or(false);
                let session = self.session.as_mut().context("not logged in")?;
                match session.with_relogin(|x| x.save_decision(&paper, &draft, confirmed))? {
                    crate::papercept::DecisionSave::Confirm(q) => Ok(json!({"confirm": q})),
                    crate::papercept::DecisionSave::Saved(m, page) => Ok(json!({"saved": m, "page": page})),
                }
            }
            "fold" => {
                let ids: Vec<String> = input.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(|p| p.as_str().map(String::from)).collect()).unwrap_or_default();
                let mut cfg = creds::load_config();
                cfg.folded.insert(self.fold_key(), ids);
                creds::save_config(&cfg)?;
                Ok(json!({}))
            }
            "paper_details" => {
                let paper = self.paper(&s("paper_id"))?;
                if let Some((info, _)) = self.cands.get(&paper.id).filter(|(i, _)| !i.abstract_text.is_empty()) {
                    return Ok(json!({"abstract": info.abstract_text, "keywords": info.keywords}));
                }
                let key = self.paper_key(&paper.id);
                if let Some(a) = self.cache.abstract_of(&key) {
                    return Ok(json!({"abstract": a.text, "keywords": a.keywords}));
                }
                let session = self.session.as_mut().context("not logged in")?;
                let (abstract_text, keywords) = session.with_relogin(|x| x.load_abstract(&paper))?;
                let _ = self.cache.put_abstract(&key, &abstract_text, &keywords);
                Ok(json!({"abstract": abstract_text, "keywords": keywords}))
            }
            "candidates" => {
                let paper = self.paper(&s("paper_id"))?;
                let refresh = input.get("refresh").and_then(Value::as_bool).unwrap_or(false);
                let key = self.paper_key(&paper.id);
                // A list new to this run (stored or read now): its ORCIDs are learnt below.
                let mut fresh_list = !self.cands.contains_key(&paper.id);
                if !refresh && !self.cands.contains_key(&paper.id) {
                    if let Some(r) = self.cache.reviewers(&key) {
                        self.cands.insert(paper.id.clone(), (r.info.clone(), r.all.clone()));
                        self.cands_stored.insert(paper.id.clone(), crate::sitecache::shown(&r.at));
                    }
                }
                if refresh || !self.cands.contains_key(&paper.id) {
                    fresh_list = true;
                    let session = self.session.as_mut().context("not logged in")?;
                    let loaded = session.with_relogin(|x| x.load_candidates(&paper))?;
                    if let Err(e) = self.cache.put_reviewers(&key, &loaded.0, &loaded.1) {
                        eprintln!("shinsa: the Reviewers list could not be stored: {e:#}");
                    }
                    self.cands.insert(paper.id.clone(), loaded);
                    self.cands_stored.remove(&paper.id);
                }
                let stored_at = self.cands_stored.get(&paper.id).cloned();
                let site = self.session.as_ref().map(|s| s.site().to_string()).unwrap_or_default();
                // The ORCIDs of the list link the reviewer marks of other sites.
                let mut marks = crate::marks::Marks::load();
                if fresh_list && marks.learn(&site, &self.cands[&paper.id].1) {
                    let _ = marks.save();
                }
                let show_blocked = input.get("show_blocked").and_then(Value::as_bool).unwrap_or(false);
                let (info, all) = &self.cands[&paper.id];
                let q = s("q").to_lowercase();
                let words: Vec<&str> = q.split_whitespace().collect();
                // PINs are numbered in order of registration: a higher one is
                // usually a younger researcher.
                let min_pin = s("min_pin").trim().parse::<u64>().ok();
                // Kinds of title to keep (see model::title_group); none listed: any.
                let titles: Vec<String> = input.get("titles").and_then(Value::as_array).map(|a| a.iter().filter_map(|t| t.as_str().map(String::from)).collect()).unwrap_or_default();
                let blocked = |c: &Candidate| marks.of(&site, &c.pin, &c.orcid).is_some_and(|(m, _)| marks.blocking(m).is_some());
                let matches = |c: &&Candidate| {
                    let hay = format!("{} {} {} {} {}", c.name, c.pin, c.affiliation, c.email, c.keywords).to_lowercase();
                    words.iter().all(|w| hay.contains(w))
                        && min_pin.is_none_or(|m| c.pin.parse::<u64>().is_ok_and(|p| p >= m))
                        && (titles.is_empty() || titles.iter().any(|t| t == crate::model::title_group(&c.title)))
                };
                let hit = |c: &&Candidate| matches(c) && (show_blocked || !blocked(c));
                let limit = input.get("limit").and_then(Value::as_u64).unwrap_or(150) as usize;
                // The ranking, moved up or down by your marks and the timeliness grade.
                let h = crate::history::History::load();
                let grades: HashMap<String, String> = h.all_records(&site, &marks).into_iter().filter_map(|(pin, _, r)| r.grade.map(|g| (pin, g))).collect();
                let mut ranked: Vec<Candidate> = all.iter().filter(hit).cloned().collect();
                for c in ranked.iter_mut() {
                    let main = marks.main(&crate::marks::key(&site, &c.pin)).rsplit('|').next().unwrap_or(&c.pin).to_string();
                    let (delta, why) = rank_adjust(&marks, marks.of(&site, &c.pin, &c.orcid).map(|(m, _)| m), grades.get(&main).map(String::as_str));
                    c.score = (c.score as i64 + delta).clamp(0, 100) as u32;
                    c.reasons.extend(why);
                }
                ranked.sort_by(|a, b| b.available.cmp(&a.available).then(a.conflict.is_some().cmp(&b.conflict.is_some())).then(b.score.cmp(&a.score)).then(a.name.cmp(&b.name)));
                let matching = ranked.len();
                ranked.truncate(limit);
                let shown = ranked;
                let hidden = if show_blocked { 0 } else { all.iter().filter(matches).filter(|c| blocked(c)).count() };
                let pins: Vec<&str> = shown.iter().map(|c| c.pin.as_str()).collect();
                let track: HashMap<String, String> = h.records(&site, &pins, &marks).into_iter().map(|(k, r)| (k, r.summary)).collect();
                // How busy each one is with you, on every site, and whether
                // automatic invitations would pass over them.
                let lim = creds::load_config().invite_defaults;
                let today = chrono::Local::now().date_naive();
                let load: HashMap<&str, Value> = shown.iter().filter_map(|c| {
                    let l = h.busy(&marks.person(&site, &c.pin, &c.orcid), today);
                    (l.open > 0 || l.last_requested.is_some()).then(|| (c.pin.as_str(), json!({"open": l.open, "last_requested": l.last_requested, "busy": l.too_busy(lim.max_open, lim.cooldown_days, today)})))
                }).collect();
                Ok(json!({"paper": info, "candidates": shown, "total": all.len(), "matching": matching,
                          "in_list": all.iter().filter(|c| c.in_list).count(), "track": track, "load": load, "stored_at": stored_at,
                          "blocked_hidden": hidden, "marks": marks_json(&marks, &site)}))
            }
            // One reviewer's entry: from a Reviewers list already read for a
            // paper, else from a PIN search of the PIN database.
            "reviewer_info" => {
                let pin = s("pin");
                if pin.is_empty() || !pin.chars().all(|c| c.is_ascii_digit()) {
                    bail!("no PIN given");
                }
                let site = self.session.as_ref().map(|s| s.site().to_string()).unwrap_or_default();
                let stored_key = format!("{site}|{pin}");
                let known = self.people.get(&pin).or_else(|| self.cands.values().flat_map(|(_, all)| all).find(|c| c.pin == pin))
                    .or_else(|| self.cache.person(&stored_key)).cloned();
                let person = match known {
                    Some(c) => c,
                    None => {
                        let session = self.session.as_mut().context("not logged in")?;
                        let (found, _) = session.with_relogin(|x| x.search_pins("PIN", &pin, 1))?;
                        let c = found.into_iter().find(|c| c.pin == pin).with_context(|| format!("PIN {pin} was not found in the PIN database"))?;
                        self.people.insert(pin.clone(), c.clone());
                        let _ = self.cache.put_person(&stored_key, &c);
                        c
                    }
                };
                let track = crate::history::History::load().record_with(&site, &pin, &crate::marks::Marks::load());
                Ok(json!({"person": person, "track": track}))
            }
            // What the hover cards show beyond the list itself, only from this
            // computer (nothing is asked of the site): for reviewers (PINs) their
            // track record and load with you, for reviews the dates seen, for
            // papers the keywords and abstract once read.
            "hover" => {
                let site = self.session.as_ref().map(|s| s.site().to_string()).unwrap_or_default();
                let journal = self.session.as_ref().and_then(|s| s.journal.as_ref()).map(|j| if j.name.trim().is_empty() { j.code.clone() } else { j.name.trim().to_string() }).unwrap_or_default();
                let list = |k: &str| input.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|p| p.as_str().map(String::from)).collect::<Vec<_>>()).unwrap_or_default();
                let (h, marks) = (crate::history::History::load(), crate::marks::Marks::load());
                let today = chrono::Local::now().date_naive();
                let mut people = serde_json::Map::new();
                for pin in list("pins").iter().filter(|p| !p.is_empty()).take(200) {
                    let rec = h.record_with(&site, pin, &marks);
                    let load = h.busy(&marks.person(&site, pin, ""), today);
                    people.insert(pin.clone(), json!({"requests": rec.requests, "summary": rec.summary, "grade": rec.grade,
                        "avg_days_to_review": rec.avg_days_to_review, "open": load.open, "last_requested": load.last_requested}));
                }
                let mut dates = serde_json::Map::new();
                for id in list("review_ids").iter().take(200) {
                    let seen = h.reviews.get(&crate::history::key(&site, &journal, id));
                    let d = self.dates.get(id);
                    if seen.is_none() && d.is_none() {
                        continue;
                    }
                    dates.insert(id.clone(), json!({
                        "requested": d.and_then(|d| d.requested).or(seen.and_then(|s| s.requested)),
                        "accepted": d.and_then(|d| d.confirmed).or(seen.and_then(|s| s.confirmed)),
                        "answered": seen.and_then(|s| s.answered), "answer": seen.map(|s| s.answer.clone()).unwrap_or_default(),
                        "last_reminder": d.and_then(|d| d.last_reminder),
                    }));
                }
                let mut abstracts = serde_json::Map::new();
                for id in list("paper_ids").iter().take(200) {
                    let got = self.cands.get(id).filter(|(i, _)| !i.abstract_text.is_empty()).map(|(i, _)| (i.abstract_text.clone(), i.keywords.clone()))
                        .or_else(|| self.cache.abstract_of(&self.paper_key(id)).map(|a| (a.text.clone(), a.keywords.clone())));
                    if let Some((text, keywords)) = got {
                        abstracts.insert(id.clone(), json!({"abstract": text, "keywords": keywords}));
                    }
                }
                Ok(json!({"people": people, "dates": dates, "papers": abstracts}))
            }
            // What Shinsa has seen of a reviewer's requests (history.rs).
            "track" => {
                let site = self.session.as_ref().map(|s| s.site().to_string()).unwrap_or_default();
                Ok(json!({"track": crate::history::History::load().record_with(&site, &s("pin"), &crate::marks::Marks::load())}))
            }
            "pin_search" => {
                let paper = self.paper(&s("paper_id"))?;
                let session = self.session.as_mut().context("not logged in")?;
                let (field, query) = (s("field"), s("query"));
                let (found, more) = session.with_relogin(|x| x.search_pins(if field.is_empty() { "Keywords" } else { &field }, &query, 5))?;
                let (info, all) = self.cands.get_mut(&paper.id).context("open the reviewer list of this paper first")?;
                let mut new = 0;
                for c in found.iter() {
                    if !all.iter().any(|x| x.pin == c.pin) {
                        all.push(c.clone());
                        new += 1;
                    }
                }
                crate::recommend::rank(info, all);
                Ok(json!({"found": found.len(), "new": new, "more_pages": more}))
            }
            "add_to_list" => {
                if self.session.as_ref().is_some_and(Session::viewer) {
                    bail!("viewer mode: your Reviewers list cannot be changed. Log in without viewer mode to do this.");
                }
                let paper_id = s("paper_id");
                let pins: Vec<String> = input.get("pins").and_then(Value::as_array).map(|a| a.iter().filter_map(|p| p.as_str().map(String::from)).collect()).unwrap_or_default();
                if pins.is_empty() {
                    bail!("no one to add");
                }
                let session = self.session.as_mut().context("not logged in")?;
                let mut results = Vec::new();
                for pin in &pins {
                    let r = session.with_relogin(|x| x.add_to_list(pin));
                    if r.is_ok() {
                        if let Some((_, all)) = self.cands.get_mut(&paper_id) {
                            if let Some(c) = all.iter_mut().find(|c| &c.pin == pin) {
                                c.in_list = true;
                            }
                        }
                    }
                    results.push(match r {
                        Ok(m) => json!({"pin": pin, "ok": true, "message": m}),
                        Err(e) => json!({"pin": pin, "ok": false, "message": format!("{e:#}")}),
                    });
                }
                Ok(json!({"results": results}))
            }
            "invite" => {
                if self.session.as_ref().is_some_and(Session::viewer) {
                    bail!("viewer mode: no invitation can be sent. Log in without viewer mode to do this.");
                }
                let paper = self.paper(&s("paper_id"))?;
                let pins: Vec<String> = input.get("pins").and_then(Value::as_array).map(|a| a.iter().filter_map(|p| p.as_str().map(String::from)).collect()).unwrap_or_default();
                let opts: InviteOptions = serde_json::from_value(input.get("options").cloned().unwrap_or(json!({})))?;
                let session = self.session.as_mut().context("not logged in")?;
                let results = session.with_relogin(|x| x.request_reviews(&paper, &pins, &opts))?;
                self.mark_queued_invited(&paper, &results);
                if let Some((_, all)) = self.cands.get_mut(&paper.id) {
                    for r in results.iter().filter(|r| r.ok) {
                        if let Some(c) = all.iter_mut().find(|c| c.pin == r.pin) {
                            c.available = false;
                            c.in_list = true;
                        }
                    }
                }
                // The invitations went out: a failure to re-read the list is only a warning.
                let warning = self.refresh_paper(&paper.id).err().map(|e| format!("The reviewers of {} could not be read again ({e:#}); use Refresh this paper.", paper.number));
                Ok(json!({"results": results, "reviews": self.reviews, "warning": warning}))
            }
            "schedules" => {
                self.store = Store::load();
                Ok(json!({"schedules": self.store.schedules}))
            }
            "queue_remove" => {
                let id = input.get("id").and_then(Value::as_u64).unwrap_or(0);
                let pin = s("pin");
                self.store = Store::load();
                let sch = self.store.schedules.iter_mut().find(|x| x.id == id).context("that schedule no longer exists")?;
                let i = sch.queue.iter().position(|b| b.pin == pin).context("that name is no longer in the list")?;
                if sch.queue.len() == 1 {
                    bail!("this is the last name in the list: delete the automatic invitations instead");
                }
                let b = sch.queue.remove(i);
                sch.log.push(scheduler::LogLine { at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(), text: format!("Removed {} from the list", b.name) });
                self.store.save()?;
                Ok(json!({"schedules": self.store.schedules}))
            }
            "schedule_save" => {
                let paper = self.paper(&s("paper_id"))?;
                let journal = self.session.as_ref().and_then(|x| x.journal.as_ref()).map(|j| j.code.clone()).context("no journal is open")?;
                let n = |k: &str| input.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
                let days = n("no_answer_days");
                let queue: Vec<(String, String)> = input
                    .get("queue")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(|b| (b["pin"].as_str().unwrap_or("").to_string(), b["name"].as_str().unwrap_or("").to_string())).collect())
                    .unwrap_or_default();
                let id = input.get("id").and_then(Value::as_u64);
                self.store = Store::load();
                let id = self.store.upsert(id, &paper, &journal, n("needed"), n("at_once"), (days > 0).then_some(days), queue)?;
                let opts: InviteOptions = serde_json::from_value(input.get("options").cloned().unwrap_or(json!({})))?;
                let site = self.session.as_ref().map(|x| x.site().to_string()).unwrap_or_default();
                if let Some(sch) = self.store.schedules.iter_mut().find(|x| x.id == id) {
                    sch.invite = InviteOptions { deadline: None, ..opts };
                    sch.site = site;
                }
                self.store.save()?;
                let report = self.run_schedules(Some(id))?;
                Ok(json!({"schedules": self.store.schedules, "report": report, "id": id, "reviews": self.reviews}))
            }
            "schedule_run" => {
                let id = input.get("id").and_then(Value::as_u64);
                let report = self.run_schedules(id)?;
                Ok(json!({"schedules": self.store.schedules, "report": report, "reviews": self.reviews}))
            }
            "staff_contacts" => {
                let paper = self.paper(&s("paper_id"))?;
                let session = self.session_mut()?;
                if session.viewer() {
                    bail!("viewer mode: messages cannot be sent. Log in without viewer mode to do this.");
                }
                let (handlers, subject) = session.with_relogin(|x| x.staff_contacts(&paper))?;
                Ok(json!({"handlers": handlers, "subject": subject}))
            }
            "staff_send" => {
                let paper = self.paper(&s("paper_id"))?;
                let to: Vec<String> = input.get("to").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                let flag = |k: &str| input.get(k).and_then(Value::as_bool).unwrap_or(false);
                let opts = ContactOptions { do_not_archive: false, my_eyes_only: flag("my_eyes_only"), do_not_copy_me: flag("do_not_copy_me") };
                let attachment = match s("attachment_b64") {
                    b if b.is_empty() => None,
                    b => {
                        let bytes = base64::engine::general_purpose::STANDARD.decode(b.as_bytes())?;
                        if bytes.len() > MAX_ATTACHMENT {
                            bail!("the attachment is larger than the site's 5 MB limit");
                        }
                        Some((s("attachment_name"), bytes))
                    }
                };
                let (subject, cc, message) = (s("subject"), s("cc"), s("message"));
                let session = self.session_mut()?;
                let sent = session.with_relogin(|x| x.contact_staff(&paper, &to, &subject, &cc, &message, &opts, attachment.as_ref().map(|(n, b)| (n.as_str(), b.as_slice()))))?;
                Ok(json!({"message": sent}))
            }
            "settings" => Ok(self.settings()),
            // The deadlines as a calendar file in ~/Downloads: written now,
            // and (with "auto") again whenever a list is read.
            "calendar_file" => {
                let mut cfg = creds::load_config();
                if let Some(on) = input.get("auto").and_then(Value::as_bool) {
                    cfg.calendar_file = on;
                    creds::save_config(&cfg)?;
                }
                if input.get("reveal").and_then(Value::as_bool).unwrap_or(false) {
                    return reveal(&crate::ics::file_path(), "finder");
                }
                let d = crate::ics::Deadlines::load();
                let path = if input.get("write").and_then(Value::as_bool).unwrap_or(false) { Some(d.write()?) } else { None };
                Ok(json!({"auto": cfg.calendar_file, "count": d.all().len(), "places": d.places.len(),
                          "path": path.map(|p| p.display().to_string()), "name": crate::ics::FILE_NAME}))
            }
            "settings_save" => {
                // Only the keys given are changed.
                let mut cfg = creds::load_config();
                let get = |k: &str| input.get(k).cloned();
                if let Some(v) = get("auto_login") {
                    cfg.auto_login = serde_json::from_value(v)?;
                }
                if let Some(v) = get("viewer") {
                    cfg.viewer = serde_json::from_value(v)?;
                }
                if let Some(v) = get("dock") {
                    let d: String = serde_json::from_value(v)?;
                    if !["", "always", "never"].contains(&d.as_str()) {
                        bail!("unknown Dock choice '{d}'");
                    }
                    cfg.dock = d;
                }
                if let Some(v) = get("icon") {
                    let i: String = serde_json::from_value(v)?;
                    if !crate::icons::known(&i) {
                        bail!("unknown icon '{i}'");
                    }
                    cfg.icon = if i == crate::icons::ICONS[0].0 { String::new() } else { i };
                }
                if let Some(v) = get("automation") {
                    let a: creds::Automation = serde_json::from_value(v)?;
                    if a.hours.is_some_and(|[f, t]| f > 23 || t > 24) {
                        bail!("sending hours are from 0 to 24");
                    }
                    if a.away.is_some_and(|[f, t]| f > t) {
                        bail!("the last day away comes before the first");
                    }
                    cfg.automation = a;
                }
                if let Some(v) = get("notify") {
                    cfg.notify = serde_json::from_value(v)?;
                }
                if let Some(v) = get("invite_defaults") {
                    let d: creds::InviteDefaults = serde_json::from_value(v)?;
                    if d.needed == 0 || d.at_once < d.needed {
                        bail!("invited at once must be at least the number of reviewers needed (at least 1)");
                    }
                    cfg.invite_defaults = d;
                }
                if let Some(v) = get("message_defaults") {
                    cfg.message_defaults = serde_json::from_value(v)?;
                }
                if let Some(v) = get("table") {
                    cfg.table = serde_json::from_value(v)?;
                }
                if let Some(v) = get("keep_texts") {
                    let on: bool = serde_json::from_value(v)?;
                    if !on && cfg.keep_texts {
                        // Turned off: what was kept is deleted.
                        crate::texts::forget()?;
                    }
                    cfg.keep_texts = on;
                }
                if let Some(v) = get("check_updates") {
                    cfg.check_updates = Some(serde_json::from_value(v)?);
                }
                if let Some(v) = get("hover") {
                    let items: Vec<String> = serde_json::from_value(v)?;
                    if let Some(bad) = items.iter().find(|k| !creds::HOVER_ITEMS.iter().any(|(h, _, _)| h == k)) {
                        bail!("unknown hover item {bad}");
                    }
                    cfg.hover = Some(items);
                }
                if let Some(v) = get("keep_site_copy") {
                    let on: bool = serde_json::from_value(v)?;
                    if on != self.cache.on() {
                        // Turned off: what was stored is deleted.
                        self.cache.forget()?;
                        self.cache = crate::sitecache::SiteCache::open(on.then(crate::sitecache::default_dir));
                    }
                    cfg.keep_site_copy = Some(on);
                }
                if let Some(v) = get("open_at_login") {
                    let on: bool = serde_json::from_value(v)?;
                    creds::set_open_at_login(on, &std::env::current_exe()?)?;
                    if on {
                        // Opening at login is only useful if Shinsa can log in by itself.
                        cfg.auto_login = true;
                    }
                }
                creds::save_config(&cfg)?;
                Ok(self.settings())
            }
            "notes" => Ok(self.notes_state(&Notes::load())),
            "notes_save" => {
                let thanks: ThanksSettings = serde_json::from_value(input.get("thanks").cloned().unwrap_or(json!({})))?;
                let confirm: Repeat = serde_json::from_value(input.get("confirm").cloned().unwrap_or(json!({})))?;
                let remind: Repeat = serde_json::from_value(input.get("remind").cloned().unwrap_or(json!({})))?;
                let site = self.session.as_ref().map(|x| x.site().to_string()).unwrap_or_default();
                let journal = self.session.as_ref().and_then(|x| x.journal.clone());
                let here = input.get("here").and_then(Value::as_bool);
                // A template chosen instead of the site's letter must exist and suit the site's pages.
                let all = crate::templates::Templates::load();
                for (what, name) in [("thanks for agreeing to review", &thanks.accept_letter), ("thanks for the review", &thanks.review_letter),
                                     ("confirmation requests", &confirm.letter), ("reminders", &remind.letter)] {
                    if name.is_empty() {
                        continue;
                    }
                    let t = all.list.iter().find(|t| &t.name == name).with_context(|| format!("the template “{name}” does not exist"))?;
                    crate::letters::check(&t.body).with_context(|| format!("letter for the {what} (“{name}”)"))?;
                }
                let mut n = Notes::load();
                let place = match (&journal, here) {
                    (Some(j), Some(on)) => Some((site.as_str(), j.code.as_str(), j.name.as_str(), on)),
                    _ => None,
                };
                n.set(thanks, confirm, remind, place, chrono::Local::now().date_naive());
                n.save()?;
                Ok(self.notes_state(&n))
            }
            "notes_remove_place" => {
                let mut n = Notes::load();
                n.remove_place(&s("site"), &s("journal"));
                n.save()?;
                Ok(self.notes_state(&n))
            }
            "notes_run" => {
                let report = self.run_notes(None)?;
                let mut v = self.notes_state(&Notes::load());
                v["report"] = json!(report);
                Ok(v)
            }
            "notes_send" => {
                let keys: Vec<String> = serde_json::from_value(input.get("keys").cloned().unwrap_or(json!([])))?;
                if keys.is_empty() {
                    bail!("select at least one note");
                }
                let report = self.run_notes(Some(&keys))?;
                let mut v = self.notes_state(&Notes::load());
                v["report"] = json!(report);
                Ok(v)
            }
            "today" => self.today_items(),
            "search_stored" => self.search_stored(&s("q")),
            "acknowledgements" => {
                let year = input.get("year").and_then(Value::as_i64).unwrap_or(0) as i32;
                Ok(acknowledgements(&crate::history::History::load(), &crate::marks::Marks::load(), year))
            }
            "update_status" => {
                let force = input.get("force").and_then(Value::as_bool).unwrap_or(false);
                if let Some(tag) = input.get("dismiss").and_then(Value::as_str) {
                    crate::update::dismiss(tag)?;
                }
                Ok(crate::update::status(force))
            }
            "timeline" => {
                // What the timeline window needs beyond the papers and reviews
                // already loaded: the Logs read before, the papers whose Log is
                // to be read, the dates remembered of each review and every
                // reviewer's track record on this site.
                let session = self.session.as_ref().context("not logged in")?;
                if session.role.as_ref().is_none_or(|r| r.kind != RoleKind::Editor) {
                    bail!("open the Associate Editor role of a journal first");
                }
                let site = session.site().to_string();
                let journal = session.journal.as_ref().map(|j| j.code.clone()).unwrap_or_default();
                let today = chrono::Local::now().date_naive();
                let logs = crate::timeline::Logs::load();
                let mut events = serde_json::Map::new();
                let mut to_read = Vec::new();
                for p in &self.papers {
                    if let Some(l) = logs.get(&site, &journal, &p.id) {
                        events.insert(p.id.clone(), json!(l.events));
                    }
                    let open = !p.next_due.is_empty() || self.reviews.iter().any(|r| r.paper_id == p.id && r.is_open());
                    if logs.needs_reading(&site, &journal, p, open, today) {
                        to_read.push(p.id.clone());
                    }
                }
                let h = crate::history::History::load();
                let mut seen = serde_json::Map::new();
                for r in &self.reviews {
                    if let Some(s) = h.reviews.get(&crate::history::key(&site, &journal, &r.review_id)) {
                        seen.insert(r.review_id.clone(), json!({"requested": s.requested, "confirmed": s.confirmed, "answered": s.answered, "answer": s.answer,
                                                                 "first_due": s.first_due, "due": s.due}));
                    }
                }
                let marks = crate::marks::Marks::load();
                let reviewers: Vec<Value> = h.all_records(&site, &marks).into_iter().map(|(pin, name, r)| json!({"pin": pin, "name": name, "record": r})).collect();
                Ok(json!({"logs": events, "to_read": to_read, "seen": seen, "reviewers": reviewers, "today": today}))
            }
            "timeline_log" => {
                // One paper's Log, read from PaperPlaza and kept.
                let id = s("paper_id");
                let p = self.papers.iter().find(|p| p.id == id).cloned().with_context(|| format!("unknown paper {id}; reload the list"))?;
                let session = self.session.as_mut().context("not logged in")?;
                if session.role.as_ref().is_none_or(|r| r.kind != RoleKind::Editor) {
                    bail!("open the Associate Editor role of a journal first");
                }
                let (site, journal) = (session.site().to_string(), session.journal.as_ref().map(|j| j.code.clone()).unwrap_or_default());
                let events = session.with_relogin(|x| x.load_log_events(&p))?;
                let today = chrono::Local::now().date_naive();
                let mut logs = crate::timeline::Logs::load();
                logs.put(&site, &journal, &p, events.clone(), today);
                logs.save()?;
                let mut h = crate::history::History::load();
                if h.add_log(&site, &journal, &events) {
                    h.save()?;
                }
                Ok(json!({"events": events}))
            }
            "site_offer" => {
                // What PaperPlaza's own page offers for one kind of note, in the open journal.
                let kind: Kind = serde_json::from_value(input.get("kind").cloned().unwrap_or(json!("accept")))?;
                let session = self.session.as_mut().context("not logged in")?;
                if session.role.as_ref().is_none_or(|r| r.kind != RoleKind::Editor) {
                    bail!("open the Associate Editor role of a journal first");
                }
                let (rows, letter) = crate::notes::offered(session, kind)?;
                let n = Notes::load();
                let all = crate::templates::Templates::load();
                let usable: Vec<Value> = all.list.iter().map(|t| json!({"name": t.name, "body": t.body, "problem": crate::letters::check(&t.body).err().map(|e| format!("{e:#}"))})).collect();
                let (copy, attach) = match kind {
                    Kind::Accept | Kind::Review => (n.thanks.copy_me, false),
                    Kind::Confirm => (n.confirm.copy_me, n.confirm.attach),
                    Kind::Remind => (n.remind.copy_me, n.remind.attach),
                };
                let rows: Vec<Value> = rows.iter().map(|d| json!({"review_id": d.review_id, "paper": d.paper, "reviewer": d.reviewer, "why": d.why})).collect();
                Ok(json!({"kind": kind, "what": kind.what(), "rows": rows, "letter": letter, "templates": usable, "chosen": n.letter_name(kind),
                          "copy_me": copy, "attach": attach, "journal": session.journal.as_ref().map(|j| j.name.clone()), "viewer": session.viewer()}))
            }
            "site_send" => {
                let kind: Kind = serde_json::from_value(input.get("kind").cloned().unwrap_or(json!(null)))?;
                let ids: Vec<String> = serde_json::from_value(input.get("ids").cloned().unwrap_or(json!([])))?;
                if ids.is_empty() {
                    bail!("select at least one review");
                }
                let letter = input.get("letter").and_then(Value::as_str).map(String::from);
                let copy = input.get("copy_me").and_then(Value::as_bool).unwrap_or(false);
                let attach = input.get("attach").and_then(Value::as_bool).unwrap_or(false);
                let session = self.session.as_mut().context("not logged in")?;
                if session.role.as_ref().is_none_or(|r| r.kind != RoleKind::Editor) {
                    bail!("open the Associate Editor role of a journal first");
                }
                let report = crate::notes::send_by_hand(session, kind, &ids, letter, copy, attach)?;
                if matches!(kind, Kind::Accept | Kind::Review) {
                    self.count_unthanked();
                }
                // The reviews' reminders and thanks shown in the table.
                let mut papers: Vec<String> = self.reviews.iter().filter(|r| ids.contains(&r.review_id)).map(|r| r.paper_id.clone()).collect();
                papers.dedup();
                for p in papers {
                    let _ = self.refresh_paper(&p);
                }
                Ok(json!({"report": report, "reviews": self.reviews, "reviews_rev": self.reviews_rev, "unthanked": self.unthanked}))
            }
            "calendar" => {
                // The user's own events (Calendar app) for the calendar views.
                if input.get("ask").and_then(Value::as_bool).unwrap_or(false) {
                    crate::calendar::request();
                }
                let date = |k: &str| input.get(k).and_then(Value::as_str).and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
                let events = match (date("from"), date("to")) {
                    (Some(a), Some(b)) => crate::calendar::events(a, b)?,
                    _ => Vec::new(),
                };
                Ok(json!({"status": crate::calendar::status(), "events": events}))
            }
            "site_letters" => {
                // PaperPlaza's letters of the open journal, as message templates (read once).
                let session = self.session.as_mut().context("not logged in")?;
                if session.role.as_ref().is_none_or(|r| r.kind != RoleKind::Editor) {
                    return Ok(json!({"templates": []}));
                }
                let k = format!("{}|{}", session.site(), session.journal.as_ref().map(|j| j.code.as_str()).unwrap_or_default());
                if !self.site_letters.contains_key(&k) {
                    let (_, accept, review) = session.with_relogin(|x| x.thank_you_page())?;
                    let (_, remind) = session.with_relogin(|x| x.site_list_page(crate::papercept::SiteList::Reminders))?;
                    let (_, confirm) = session.with_relogin(|x| x.site_list_page(crate::papercept::SiteList::Confirmations))?;
                    let list = [("accept", accept), ("review", review), ("confirm", confirm), ("remind", remind)]
                        .into_iter()
                        .filter(|(_, l)| !l.trim().is_empty())
                        .map(|(kind, l)| crate::letters::from_site(kind, &l))
                        .collect();
                    self.site_letters.insert(k.clone(), list);
                }
                Ok(json!({"templates": self.site_letters[&k]}))
            }
            "automation_status" => {
                let cfg = creds::load_config();
                let site = self.session.as_ref().map(|x| x.site().to_string()).unwrap_or_default();
                let n = Notes::load();
                Ok(json!({"paused": cfg.automation.paused, "pending": n.pending.iter().filter(|p| p.site == site).count(), "notes_on": n.is_on(&site),
                          "notes_no_journal": n.any_on() && n.journals.is_empty(), "unthanked": self.unthanked,
                          "reviews_rev": self.reviews_rev}))
            }
            "activity" => {
                let mut all = crate::activity::load();
                all.reverse();
                Ok(json!({"entries": all}))
            }
            "reveal_settings" => {
                let dir = creds::config_dir();
                std::fs::create_dir_all(&dir)?;
                if !cfg!(test) {
                    open_with_system(&dir, "open")?;
                }
                Ok(json!({}))
            }
            "schedule_preview" => {
                // Every site with active schedules, each with its own login.
                self.session.as_ref().context("not logged in")?;
                self.store = Store::load();
                let sites = self.in_order(self.store.schedules.iter().filter(|s| s.state == State::Active).map(|s| s.site.clone()).filter(|s| !s.is_empty()));
                let (mut lines, mut any) = (Vec::new(), false);
                for site in sites {
                    let store = Store::load();
                    let got = self.with_site(&site, |session| {
                        let (journal, role) = (session.journal.clone(), session.role.clone());
                        let out = scheduler::preview(session, &store);
                        let _ = session.restore(journal, role);
                        out
                    });
                    match got {
                        Ok((l, a)) => {
                            any |= a;
                            lines.extend(l.into_iter().map(|x| self.on_site(&site, x)));
                        }
                        Err(e) => lines.push(self.on_site(&site, format!("cannot check: {e:#}"))),
                    }
                }
                Ok(json!({"lines": lines, "any": any}))
            }
            "schedule_set_all" => {
                // Pause every active schedule, or resume every paused one.
                let (from, to) = if s("state") == "paused" { (State::Active, State::Paused) } else { (State::Paused, State::Active) };
                self.store = Store::load();
                for sch in self.store.schedules.iter_mut().filter(|x| x.state == from) {
                    sch.state = to;
                }
                self.store.save()?;
                Ok(json!({"schedules": self.store.schedules}))
            }
            "settings_export" => {
                let doc = creds::export_settings()?;
                let path = unique_download(&format!("Shinsa settings {}.json", chrono::Local::now().format("%Y-%m-%d")))?;
                std::fs::write(&path, serde_json::to_vec_pretty(&doc)?)?;
                reveal(&path, "finder")?;
                Ok(json!({"path": path}))
            }
            "settings_import" => {
                let doc: Value = serde_json::from_str(&s("text")).context("this file is not a Shinsa settings export")?;
                let backup = creds::import_settings(&doc)?;
                // Start again from the imported settings: log out, reload the schedules.
                if let Some(mut x) = self.session.take() {
                    x.logout();
                }
                self.papers.clear();
                self.loaded = None;
                self.reviews.clear();
                self.plans.clear();
                self.cands.clear();
                self.people.clear();
                self.archives.clear();
                self.store = Store::load();
                let mut st = self.state();
                st["backup"] = json!(backup);
                Ok(st)
            }
            "schedule_set" => {
                let id = input.get("id").and_then(Value::as_u64).unwrap_or(0);
                self.store = Store::load();
                let sch = self.store.schedules.iter_mut().find(|x| x.id == id).context("that schedule no longer exists")?;
                match s("state").as_str() {
                    "paused" if sch.state == State::Active => sch.state = State::Paused,
                    "active" if sch.state == State::Paused => sch.state = State::Active,
                    other => bail!("cannot set a {:?} schedule to '{other}'", sch.state),
                }
                self.store.save()?;
                Ok(json!({"schedules": self.store.schedules}))
            }
            "schedule_delete" => {
                let id = input.get("id").and_then(Value::as_u64).unwrap_or(0);
                self.store = Store::load();
                self.store.schedules.retain(|x| x.id != id);
                self.store.save()?;
                Ok(json!({"schedules": self.store.schedules}))
            }
            "execute" => self.execute(input.get("plan_id").and_then(Value::as_u64).unwrap_or(0)),
            "account_save" => {
                // Settings → Accounts (or the start screen): a site's login, password and use.
                let site = s("site");
                if !SITES.iter().any(|(h, _)| *h == site) {
                    bail!("unknown site {site}");
                }
                let (id, pw) = (s("login_id").trim().to_string(), s("password"));
                let mut cfg = creds::load_config();
                let before = cfg.login_for(&site).unwrap_or_default();
                if id.is_empty() {
                    cfg.logins.remove(&site);
                    if site == SITES[0].0 {
                        cfg.login_id = None;
                    }
                } else {
                    cfg.logins.insert(site.clone(), id.clone());
                    if site == SITES[0].0 {
                        cfg.login_id = Some(id.clone());
                    }
                }
                let used = input.get("use").and_then(Value::as_bool).unwrap_or(true);
                cfg.unused_sites.retain(|u| *u != site);
                if !used {
                    cfg.unused_sites.push(site.clone());
                }
                creds::save_config(&cfg)?;
                let mut warning = None;
                if !id.is_empty() && !pw.is_empty() {
                    if let Err(e) = creds::set_password(&creds::account(&site, &id), &pw) {
                        warning = Some(format!("The password could not be saved: {e:#}"));
                    }
                }
                if before != id {
                    self.failed.remove(&site);
                }
                let mut st = self.state();
                if let Some(w) = warning {
                    st["warning"] = json!(w);
                }
                Ok(st)
            }
            "account_test" => {
                // One login to check the details (viewer mode), then log out.
                let site = s("site");
                let id = s("login_id").trim().to_string();
                if !SITES.iter().any(|(h, _)| *h == site) || id.is_empty() {
                    bail!("give the site and the login");
                }
                let pw = Some(s("password")).filter(|p| !p.is_empty()).or_else(|| saved_password(&site, &id)).context("give the password (none is saved)")?;
                let mut t = Session::new(self.trace.clone(), true)?.for_site(&site)?;
                t.login(&id, &pw)?;
                let n = t.journals.len() + t.conferences.len();
                t.logout();
                Ok(json!({"ok": true, "places": n}))
            }
            "connect" => {
                let viewer = input.get("viewer").and_then(Value::as_bool).unwrap_or_else(|| creds::load_config().viewer);
                let given: HashMap<String, String> = serde_json::from_value(input.get("passwords").cloned().unwrap_or(json!({}))).unwrap_or_default();
                let remember = input.get("remember").and_then(Value::as_bool).unwrap_or(true);
                self.connect(viewer, &given, remember)
            }
            "forget" => {
                let site = Some(s("site")).filter(|x| !x.is_empty()).unwrap_or_else(|| SITES[0].0.to_string());
                if let Some(id) = creds::load_config().login_for(&site) {
                    creds::delete_password(&creds::account(&site, &id)).ok();
                }
                Ok(self.state())
            }
            "logout" => {
                if let Some(mut s) = self.session.take() {
                    s.logout();
                }
                // Every site: reads still running are dropped when they end.
                self.generation += 1;
                for (_, p) in self.parked.drain() {
                    if let Some(mut o) = p.session {
                        o.logout();
                    }
                }
                self.rows.clear();
                self.reading.clear();
                self.failed.clear();
                self.papers.clear();
                self.loaded = None;
                self.reviews.clear();
                self.plans.clear();
                Ok(self.state())
            }
            _ => bail!("unknown request {name}"),
        }
    }

    /// Save a downloaded file in files_dir() and remember it.
    fn keep_file(&mut self, d: Download, fallback: &str, cmd: &str) -> Result<usize> {
        let ext = if d.mime.contains("pdf") || cmd.ends_with("pdf") { "pdf" } else { cmd.rsplit("__").next().filter(|e| e.len() <= 5 && *e != cmd).unwrap_or("bin") };
        let name = if d.name.is_empty() { format!("{fallback}.{ext}") } else { d.name.clone() };
        let name: String = name.chars().map(|c| if matches!(c, '/' | ':' | '\\') || c.is_control() { '-' } else { c }).collect();
        let dir = creds::files_dir().join(self.files.len().to_string());
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(&name);
        std::fs::write(&path, &d.bytes)?;
        let mime = if ext == "pdf" { "application/pdf".to_string() } else if d.mime.is_empty() { "application/octet-stream".into() } else { d.mime };
        self.files.push(Stored { name, mime, path });
        Ok(self.files.len() - 1)
    }

    fn paper(&self, id: &str) -> Result<Paper> {
        self.papers.iter().find(|p| same_id(&p.id, id)).cloned().with_context(|| format!("paper {id} is not loaded; reload the list"))
    }

    fn session_mut(&mut self) -> Result<&mut Session> {
        self.session.as_mut().context("not logged in")
    }

    /// The open journal, for the memos: "site|journal".
    fn memo_place(&self) -> Result<String> {
        let s = self.session.as_ref().context("not logged in")?;
        let j = s.journal.as_ref().context("no journal is open")?;
        Ok(format!("{}|{}", s.site(), j.code))
    }

    /// Where the collapsed papers of the open journal are remembered.
    fn fold_key(&self) -> String {
        let s = self.session.as_ref();
        format!("{} {}", s.map(|x| x.site()).unwrap_or(""), s.and_then(|x| x.journal.as_ref()).map(|j| j.code.as_str()).unwrap_or(""))
    }

    fn state(&self) -> Value {
        let cfg = creds::load_config();
        let sites: Vec<Value> = SITES
            .iter()
            .map(|(host, name)| {
                let id = cfg.login_for(host).unwrap_or_default();
                let saved = !id.is_empty() && creds::get_password(&creds::account(host, &id)).is_some();
                // Logged in now (open, set aside, or being read).
                let open = self.session.as_ref().is_some_and(|s| s.site() == *host)
                    || self.parked.get(*host).is_some_and(|p| p.session.is_some())
                    || self.reading.contains(*host);
                let used = !id.is_empty() && !cfg.unused_sites.iter().any(|u| u == host);
                json!({"host": host, "name": name, "login_id": id, "has_saved_password": saved, "open": open, "used": used,
                       "error": self.failed.get(*host)})
            })
            .collect();
        let site = self.session.as_ref().map(|s| s.site().to_string()).or(cfg.site.clone()).unwrap_or_else(|| SITES[0].0.to_string());
        let mine = sites.iter().find(|x| x["host"] == site.as_str()).cloned().unwrap_or(json!({}));
        let (saved_id, has_saved_password) = (mine["login_id"].as_str().unwrap_or("").to_string(), mine["has_saved_password"].as_bool().unwrap_or(false));
        let prefs = json!({"invite_defaults": cfg.invite_defaults, "message_defaults": cfg.message_defaults, "table": cfg.table, "hover": cfg.hover_items()});
        let place = cfg.place_for(&site);
        match &self.session {
            None => json!({"logged_in": false, "site": site, "sites": sites, "login_id": saved_id, "has_saved_password": has_saved_password,
                           "saved_journal": place.journal, "saved_role": place.role_label, "saved_viewer": cfg.viewer,
                           "auto_login": cfg.auto_login, "prefs": prefs}),
            Some(s) => json!({
                "logged_in": true, "site": site, "sites": sites, "login_id": s.login_id(), "has_saved_password": has_saved_password, "viewer": s.viewer(), "keep_site_copy": self.cache.on(),
                "journals": s.menu(), "journal": s.journal, "roles": s.roles, "role": s.role,
                "saved_journal": place.journal, "saved_role": place.role_label, "prefs": prefs,
            }),
        }
    }

    fn plan(&mut self, rq: PlanRequest) -> Result<Value> {
        if rq.review_ids.is_empty() {
            bail!("select at least one review");
        }
        let mut reviews = Vec::new();
        for id in &rq.review_ids {
            let r = self.reviews.iter().find(|r| &r.review_id == id).with_context(|| format!("unknown review {id}; reload the list"))?;
            reviews.push(r.clone());
        }
        let act = match rq.action.as_str() {
            "contact" => {
                if rq.message.trim().is_empty() {
                    bail!("write a message");
                }
                let attachment = if rq.attachment_b64.is_empty() {
                    None
                } else {
                    let bytes = base64::engine::general_purpose::STANDARD.decode(rq.attachment_b64.as_bytes())?;
                    if bytes.len() > MAX_ATTACHMENT {
                        bail!("the attachment is larger than the site's 5 MB limit");
                    }
                    Some((rq.attachment_name.clone(), bytes))
                };
                Act::Contact {
                    cc: rq.cc.clone(),
                    opts: ContactOptions { do_not_archive: rq.do_not_archive, my_eyes_only: rq.my_eyes_only, do_not_copy_me: rq.do_not_copy_me },
                    attachment,
                }
            }
            "cancel" => Act::Cancel,
            "uncancel" => Act::Uncancel,
            "extend" if !rq.until.is_empty() => {
                let until = chrono::NaiveDate::parse_from_str(&rq.until, "%Y-%m-%d").context("choose the new due date")?;
                Act::ExtendTo { until }
            }
            "extend" => {
                if !EXTENSIONS.contains(&rq.days) {
                    bail!("choose one of the extensions the site offers");
                }
                Act::Extend { days: rq.days }
            }
            other => bail!("unknown action {other}"),
        };
        let contact = matches!(act, Act::Contact { .. });
        let notify = rq.notify && matches!(act, Act::Extend { .. } | Act::ExtendTo { .. } | Act::Cancel);
        if contact || notify {
            templates::check(&rq.subject)?;
            templates::check(&rq.message)?;
        }
        if notify && rq.message.trim().is_empty() {
            bail!("write the message telling the reviewers about the new deadline");
        }
        let mut items: Vec<PlanItem> = Vec::new();
        for r in reviews {
            let mut skip = match act {
                Act::Contact { .. } => None,
                Act::Uncancel if !r.state.to_lowercase().starts_with("cancel") => Some(format!("skipped: not canceled ({})", r.status_raw)),
                Act::Uncancel => None,
                _ if !r.is_open() => Some(format!("skipped: {}", r.status_raw)),
                _ => None,
            };
            let (mut subject, mut message, mut note) = (String::new(), String::new(), String::new());
            if let (Act::ExtendTo { until }, None) = (&act, &skip) {
                let day = |d: chrono::NaiveDate| d.format("%B %-d, %Y").to_string();
                match r.due {
                    None => skip = Some("skipped: the current due date is not known".into()),
                    Some(due) if due >= *until => skip = Some(format!("skipped: already due {}", day(due))),
                    Some(due) if (*until - due).num_days() > 120 => skip = Some(format!("skipped: more than 120 days after the current due date ({})", day(due))),
                    Some(due) => {
                        let steps = extension_steps((*until - due).num_days());
                        let list = steps.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(" + ");
                        let n = steps.len();
                        note = format!("{} → {}: {list} days ({n} extension{})", day(due), day(*until), if n == 1 { "" } else { "s" });
                    }
                }
            }
            if contact {
                match self.fill_for(&r, &rq.subject, &rq.message) {
                    Ok((s, m)) => (subject, message) = (s, m),
                    Err(e) => skip = Some(format!("{e:#}")),
                }
            }
            if notify && skip.is_none() {
                // The message (extensions: with the expected new date; when sent,
                // it is filled in again with the date PaperPlaza answers).
                let mut after = r.clone();
                after.due = match act {
                    Act::Extend { days } => r.due.map(|d| d + chrono::Duration::days(days as i64)),
                    Act::ExtendTo { until } => Some(until),
                    _ => r.due,
                };
                match self.fill_for(&after, &rq.subject, &rq.message) {
                    Ok((s, m)) => (subject, message) = (s, m),
                    Err(e) => skip = Some(format!("{}, as the message could not be prepared: {e:#}", if matches!(act, Act::Cancel) { "not canceled" } else { "not extended" })),
                }
            }
            items.push(PlanItem { review: r, subject, message, skip, note });
        }
        let id = self.next_plan;
        self.next_plan += 1;
        let preview: Vec<Value> = items
            .iter()
            .map(|i| {
                json!({"review_id": i.review.review_id, "paper_id": i.review.paper_id, "reviewer": i.review.reviewer,
                       "pin": i.review.pin, "status": i.review.status_raw, "subject": i.subject, "message": i.message, "skip": i.skip, "note": i.note})
            })
            .collect();
        let notice = notify.then(|| Notice {
            subject: rq.subject.clone(),
            message: rq.message.clone(),
            cc: rq.cc.clone(),
            opts: ContactOptions { do_not_archive: rq.do_not_archive, my_eyes_only: rq.my_eyes_only, do_not_copy_me: rq.do_not_copy_me },
        });
        self.plans.insert(id, Plan { act, items, notice });
        Ok(json!({"plan_id": id, "items": preview, "notify": notify}))
    }

    /// Subject and message with the placeholders filled in for review `r`.
    fn fill_for(&mut self, r: &Review, subject: &str, message: &str) -> Result<(String, String)> {
        templates::check(subject)?;
        templates::check(message)?;
        if templates::needs_details(&format!("{subject} {message}")) && !self.dates.contains_key(&r.review_id) {
            let session = self.session.as_mut().context("not logged in")?;
            let d = session.with_relogin(|x| x.review_dates(r)).context("could not read the review dates")?;
            if let Some(j) = session.journal.as_ref() {
                let mut h = crate::history::History::load();
                let journal = if j.name.trim().is_empty() { j.code.as_str() } else { j.name.trim() };
                if h.add_dates(session.site(), journal, &r.review_id, &d) {
                    let _ = h.save();
                }
            }
            self.dates.insert(r.review_id.clone(), d);
        }
        let journal = self.session.as_ref().and_then(|x| x.journal.as_ref()).map(|j| j.name.clone()).unwrap_or_default();
        let paper = self.papers.iter().find(|p| p.id == r.paper_id);
        let v = templates::values(r, paper, &journal, self.dates.get(&r.review_id), &Templates::load().signature, chrono::Local::now().date_naive());
        Ok((templates::fill(subject, &v), templates::fill(message, &v)))
    }

    fn execute(&mut self, plan_id: u64) -> Result<Value> {
        let plan = self.plans.remove(&plan_id).context("this preview has expired; preview again")?;
        let session = self.session.as_mut().context("not logged in")?;
        let signature = if plan.notice.is_some() { Templates::load().signature } else { String::new() };
        let journal = session.journal.as_ref().map(|j| j.name.clone()).unwrap_or_default();
        let mut results = Vec::new();
        let mut touched: Vec<String> = Vec::new();
        for item in &plan.items {
            let r = &item.review;
            // The new due date, for the notice (None: not known).
            let mut new_due: Option<chrono::NaiveDate> = None;
            let outcome = if let Some(why) = &item.skip {
                Err(anyhow!("{why}"))
            } else {
                match &plan.act {
                    Act::Contact { cc, opts, attachment } => session.with_relogin(|s| {
                        s.contact_reviewer(r, &item.subject, cc, &item.message, opts, attachment.as_ref().map(|(n, b)| (n.as_str(), b.as_slice())))
                    }),
                    Act::Cancel => session.with_relogin(|s| s.cancel_review(r)),
                    Act::Uncancel => session.with_relogin(|s| s.uncancel_review(r)),
                    Act::Extend { days } => session.with_relogin(|s| s.extend_by(r, *days)).map(|(m, d)| {
                        new_due = d;
                        m
                    }),
                    // A new login is tried only before the first step: later errors are
                    // rewritten (with the steps made), so they are not seen as an expiry.
                    Act::ExtendTo { until } => session.with_relogin(|s| s.extend_until_dated(r, *until)).map(|(m, d)| {
                        new_due = Some(d);
                        m
                    }),
                }
            };
            if !touched.contains(&r.paper_id) {
                touched.push(r.paper_id.clone());
            }
            // Done: tell the reviewer (a new deadline: the date the site answered).
            let mut warn = false;
            let canceling = matches!(plan.act, Act::Cancel);
            let outcome = match (outcome, &plan.notice) {
                (Ok(m), Some(n)) => {
                    let due = if canceling { Some(r.due) } else { new_due.map(Some) };
                    let told = match due {
                        None => Err(anyhow!("the new due date could not be read from PaperPlaza's answer")),
                        Some(d) => {
                            let mut after = r.clone();
                            after.due = d;
                            let paper = self.papers.iter().find(|p| p.id == r.paper_id);
                            let v = templates::values(&after, paper, &journal, self.dates.get(&r.review_id), &signature, chrono::Local::now().date_naive());
                            let (subject, message) = (templates::fill(&n.subject, &v), templates::fill(&n.message, &v));
                            session.with_relogin(|s| s.contact_reviewer(r, &subject, &n.cc, &message, &n.opts, None))
                        }
                    };
                    Ok(match told {
                        Ok(sent) => format!("{m}. Message: {sent}"),
                        Err(e) => {
                            warn = true;
                            format!("{m}. The message about it was NOT sent: {e:#}. Send it with Message… ({}).", if canceling { "the request stays canceled" } else { "do not extend again" })
                        }
                    })
                }
                (o, _) => o,
            };
            results.push(match outcome {
                Ok(m) => json!({"review_id": r.review_id, "reviewer": r.reviewer, "paper_id": r.paper_id, "ok": true, "warn": warn, "message": m}),
                Err(e) => json!({"review_id": r.review_id, "reviewer": r.reviewer, "paper_id": r.paper_id, "ok": false, "message": format!("{e:#}")}),
            });
        }
        // Refresh the papers that were touched so the table shows the server's state.
        for pid in touched {
            if let Some(p) = self.papers.iter().find(|p| p.id == pid).cloned() {
                if let Ok(fresh) = session.with_relogin(|s| s.load_reviews_logged(&p)) {
                    self.reviews.retain(|r| r.paper_id != pid);
                    self.reviews.extend(fresh);
                }
            }
        }
        self.after_read();
        Ok(json!({"results": results, "reviews": self.reviews}))
    }
}


/// The reviewer marks for the page: the tags, every mark (by "site|pin"),
/// and the PINs linked to a mark by their ORCID.
/// The reviewers who sent a review in `year` (by the date it was
/// received), by site and journal, with how many and when: for a journal's
/// thank-you list or a reviewer's proof of review. A PIN you said is the
/// same person as another counts under that one. Also the years known.
fn acknowledgements(h: &crate::history::History, marks: &crate::marks::Marks, year: i32) -> Value {
    use chrono::Datelike;
    let names: HashMap<&str, &str> = SITES.iter().map(|(h, n)| (*h, *n)).collect();
    let mut years: Vec<i32> = Vec::new();
    // (site, journal, main PIN) → (name, dates)
    let mut by: BTreeMap<(String, String, String), (String, Vec<chrono::NaiveDate>)> = BTreeMap::new();
    for (k, x) in &h.reviews {
        let Some(d) = x.state_date.filter(|_| crate::history::is_received(&x.state)) else { continue };
        if !years.contains(&d.year()) {
            years.push(d.year());
        }
        if d.year() != year || x.pin.is_empty() {
            continue;
        }
        let site = k.split('|').next().unwrap_or("").to_string();
        let main = marks.main(&crate::marks::key(&site, &x.pin)).rsplit('|').next().unwrap_or(&x.pin).to_string();
        let e = by.entry((site, x.journal.clone(), main)).or_default();
        if e.0.is_empty() || !x.name.is_empty() {
            e.0 = if x.name.is_empty() { e.0.clone() } else { x.name.clone() };
        }
        e.1.push(d);
    }
    years.sort_unstable_by(|a, b| b.cmp(a));
    let list: Vec<Value> = by.into_iter().map(|((site, journal, pin), (name, mut dates))| {
        dates.sort();
        json!({"site": site, "site_name": names.get(site.as_str()).copied().unwrap_or(site.as_str()), "journal": journal, "pin": pin, "name": name, "count": dates.len(), "dates": dates})
    }).collect();
    json!({"year": year, "years": years, "list": list, "signature": Templates::load().signature})
}

/// Points added to (or taken from) a candidate's score by your marks (12
/// per tag that moves up or down, at most 20 either way) and the timeliness
/// grade (A +8, B +4, D -4, E -8), with the reasons.
fn rank_adjust(marks: &crate::marks::Marks, mark: Option<&crate::marks::Mark>, grade: Option<&str>) -> (i64, Vec<String>) {
    let mut why = Vec::new();
    let mut by_tags = 0i64;
    for t in mark.map(|m| m.tags.as_slice()).unwrap_or_default() {
        match marks.tags.iter().find(|x| &x.name == t).map(|x| x.ranking()) {
            Some(1) => { by_tags += 12; why.push(format!("moved up: marked “{t}”")); }
            Some(-1) => { by_tags -= 12; why.push(format!("moved down: marked “{t}”")); }
            _ => {}
        }
    }
    let by_grade = match grade { Some("A") => 8, Some("B") => 4, Some("D") => -4, Some("E") => -8, _ => 0 };
    if by_grade != 0 {
        why.push(format!("moved {}: timeliness {}", if by_grade > 0 { "up" } else { "down" }, grade.unwrap_or("")));
    }
    (by_tags.clamp(-20, 20) + by_grade, why)
}

fn marks_json(m: &crate::marks::Marks, site: &str) -> Value {
    let names: HashMap<&str, &str> = crate::papercept::SITES.iter().map(|(h, n)| (*h, *n)).collect();
    let list: Vec<Value> = m.list.iter().map(|(k, x)| {
        let mut v = serde_json::to_value(x).unwrap_or_default();
        v["key"] = json!(k);
        v["site_name"] = json!(names.get(x.site.as_str()).copied().unwrap_or(x.site.as_str()));
        v["blocking"] = json!(m.blocking(x));
        v
    }).collect();
    let linked: BTreeMap<&String, &str> = m.linked.iter().filter_map(|(k, o)| m.list.iter().find(|(_, x)| &x.orcid == o).map(|(mk, _)| (k, mk.as_str()))).collect();
    let tags: Vec<Value> = m.tags.iter().map(|t| json!({"name": t.name, "block": t.block, "colour": t.colour, "rank": t.ranking()})).collect();
    // The PINs you said are the same person as another ("site|pin" → "site|pin").
    json!({"tags": tags, "list": list, "linked": linked, "same": m.same, "colours": crate::marks::COLOURS, "site": site})
}

/// The password saved for a login on another site (tests: the replay's).
fn saved_password(site: &str, login: &str) -> Option<String> {
    if cfg!(test) {
        return std::env::var("SHINSA_TEST_OTHER_PASSWORD").ok();
    }
    creds::get_password(&creds::account(site, login))
}

/// The reviewer list: the open journal's, or every journal's (then back to the open one).
fn read_assignments(session: &mut Session, include_all: bool, everywhere: bool, warnings: &mut Vec<String>) -> Result<Vec<Assignment>> {
    if !everywhere {
        return session.with_relogin(|s| s.load_assignments(include_all));
    }
    let (j, r) = (session.journal.clone(), session.role.clone());
    let got = session.with_relogin(|s| s.load_assignments_everywhere(include_all));
    session.with_relogin(|s| s.restore(j.clone(), r.clone()))?;
    let (list, problems) = got?;
    warnings.extend(problems);
    Ok(list)
}

/// A row of the reviewer list, by review ID and (when several journals are shown) journal code.
fn find_assignment(list: &[Assignment], id: &str, journal: &str, site: &str) -> Result<Assignment> {
    list.iter()
        .find(|a| a.review_id == id && (journal.is_empty() || a.journal.eq_ignore_ascii_case(journal)) && (site.is_empty() || a.site == site))
        .cloned()
        .with_context(|| format!("unknown review {id}; reload the list"))
}

/// Run a reviewer action in the Reviewer's workspace of journal `code` (a row
/// of "All journals"), then return to the journal and role open before.
fn in_reviewer_journal<T>(session: &mut Session, code: &str, mut op: impl FnMut(&mut Session) -> Result<T>) -> Result<T> {
    if code.is_empty() || session.journal.as_ref().is_some_and(|j| j.code.eq_ignore_ascii_case(code)) {
        return session.with_relogin(op);
    }
    let (j, r) = (session.journal.clone(), session.role.clone());
    let out = session.with_relogin(|s| {
        s.enter_reviewer(code)?;
        op(s)
    });
    let _ = session.with_relogin(|s| s.restore(j.clone(), r.clone()));
    out
}

/// Open a file in Preview, show it in the Finder, or copy it to ~/Downloads.
pub fn reveal(path: &std::path::Path, how: &str) -> Result<Value> {
    let path = if how == "downloads" {
        let to = unique_download(&path.file_name().context("no file name")?.to_string_lossy())?;
        std::fs::copy(path, &to)?;
        to
    } else {
        path.to_path_buf()
    };
    if !cfg!(test) {
        open_with_system(&path, how)?;
    }
    Ok(json!({"path": path}))
}

/// Open a web address, file or folder with the system: "open" (the default
/// program), "preview" (Preview on macOS), "finder"/"downloads" (show it in
/// the Finder or File Explorer).
fn open_with_system(path: &std::path::Path, how: &str) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let p = path.to_string_lossy().replace('"', "");
        let mut c = std::process::Command::new("explorer.exe");
        if matches!(how, "finder" | "downloads") {
            c.raw_arg(format!("/select,\"{p}\""));
        } else {
            c.raw_arg(format!("\"{p}\""));
        }
        c.spawn().context("cannot run File Explorer")?;
    }
    #[cfg(target_os = "macos")]
    {
        let mut c = std::process::Command::new("open");
        match how {
            "preview" => c.args(["-a", "Preview"]).arg(path),
            "finder" | "downloads" => c.arg("-R").arg(path),
            _ => c.arg(path),
        };
        c.spawn().context("cannot run 'open'")?;
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let target = if matches!(how, "finder" | "downloads") { path.parent().unwrap_or(path) } else { path };
        std::process::Command::new("xdg-open").arg(target).spawn().context("cannot run 'xdg-open'")?;
    }
    let _ = how;
    Ok(())
}

/// A free name in ~/Downloads ("name.pdf", "name 2.pdf", …).
fn unique_download(name: &str) -> Result<PathBuf> {
    let name: String = name.chars().map(|c| if matches!(c, '/' | ':' | '\\') || c.is_control() { '-' } else { c }).collect();
    if name.is_empty() {
        bail!("no file name");
    }
    let dir = if cfg!(test) { creds::files_dir() } else { creds::home().join("Downloads") };
    std::fs::create_dir_all(&dir)?;
    let (stem, ext) = match name.rsplit_once('.') {
        Some((a, b)) if !a.is_empty() => (a.to_string(), format!(".{b}")),
        _ => (name.clone(), String::new()),
    };
    (1..1000).map(|i| dir.join(if i == 1 { format!("{stem}{ext}") } else { format!("{stem} {i}{ext}") })).find(|p| !p.exists()).context("no free file name")
}

fn html(body: String) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(body)
        .with_header("Content-Type: text/html; charset=utf-8".parse::<Header>().unwrap())
        .with_header("Cache-Control: no-store".parse::<Header>().unwrap())
        .with_header("Content-Security-Policy: default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'".parse::<Header>().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Same API calls the page makes, against the replay server (see replay_test.rs).
    #[test]
    fn stored_site_copy() {
        let Ok(dir) = std::env::var("SHINSA_CAPTURES") else { return };
        let _guard = creds::folder_lock();
        let (base, _) = crate::replay_test::serve(dir);
        let cfg = std::env::temp_dir().join(format!("shinsa-test-{}", std::process::id()));
        unsafe {
            std::env::set_var("SHINSA_PORTAL", format!("{base}/conferences/scripts/"));
            std::env::set_var("SHINSA_CONFIG_DIR", &cfg);
        }
        let _ = std::fs::remove_dir_all(cfg.join("site-cache"));
        let mut app = App::new(None, "t".into(), 0);
        app.api("login", json!({"login_id": "someone@example.org", "password": "x"})).unwrap();
        let st = app.api("journal", json!({"code": "tac"})).unwrap();
        let editor = st["roles"].as_array().unwrap().iter().find(|r| r["kind"] == "editor").unwrap()["command"].as_str().unwrap().to_string();
        app.api("role", json!({"command": editor})).unwrap();
        assert_eq!(app.api("stored_list", json!({"include_all": false})).unwrap()["stored"], false);

        let read = app.api("load", json!({"include_all": false})).unwrap();
        let n = read["papers"].as_array().unwrap().len();
        assert!(n > 0);
        let st = app.api("stored_list", json!({"include_all": false})).unwrap();
        assert_eq!(st["stored"], true);
        assert_eq!(st["listing"]["papers"].as_array().unwrap().len(), n);
        assert_eq!(st["listing"]["reviews"], read["reviews"]);
        assert_eq!(st["listing"]["warnings"], json!([]));
        assert_eq!(app.api("stored_list", json!({"include_all": true})).unwrap()["stored"], false, "each scope its own list");
        assert!(app.settings()["site_copy_bytes"].as_u64().unwrap() > 0);

        // A new start finds it.
        let mut again = App::new(None, "t".into(), 0);
        again.api("login", json!({"login_id": "someone@example.org", "password": "x"})).unwrap();
        again.api("journal", json!({"code": "tac"})).unwrap();
        again.api("role", json!({"command": editor})).unwrap();
        assert_eq!(again.api("stored_list", json!({"include_all": false})).unwrap()["stored"], true);

        app.api("site_copy_forget", json!({})).unwrap();
        assert_eq!(app.api("stored_list", json!({"include_all": false})).unwrap()["stored"], false);
        assert!(!cfg.join("site-cache").exists());

        // Turned off: nothing is kept, and what was kept is deleted.
        app.api("load", json!({"include_all": false})).unwrap();
        assert!(cfg.join("site-cache").exists());
        let s = app.api("settings_save", json!({"keep_site_copy": false})).unwrap();
        assert_eq!(s["keep_site_copy"], false);
        assert!(!cfg.join("site-cache").exists());
        app.api("load", json!({"include_all": false})).unwrap();
        assert!(!cfg.join("site-cache").exists());
        assert_eq!(app.api("stored_list", json!({"include_all": false})).unwrap()["stored"], false);
        app.api("settings_save", json!({"keep_site_copy": true})).unwrap();
        assert!(app.cache.on());
    }

    #[test]
    #[ignore]
    fn ui_replay() {
        use crate::replay_test::{x, xn};
        let Ok(dir) = std::env::var("SHINSA_CAPTURES") else { return };
        let _guard = creds::folder_lock();
        let (base, seen) = crate::replay_test::serve(dir);
        let cfg = std::env::temp_dir().join(format!("shinsa-test-{}", std::process::id()));
        unsafe {
            std::env::set_var("SHINSA_PORTAL", format!("{base}/conferences/scripts/"));
            std::env::set_var("SHINSA_CONFIG_DIR", &cfg);
        }
        let mut app = App::new(None, "t".into(), 0);
        let st = app.api("login", json!({"login_id": "someone@example.org", "password": "x"})).unwrap();
        assert_eq!(st["logged_in"], true);
        let st = app.api("journal", json!({"code": "tac"})).unwrap();
        assert_eq!(st["roles"][0]["label"], "Associate Editor");
        assert_eq!(st["roles"][1]["kind"], "reviewer");

        app.api("role", json!({"command": "AccessReviewerspace"})).unwrap();
        let mine = app.api("load", json!({"include_all": true})).unwrap();
        assert_eq!(mine["mode"], "reviewer");
        assert_eq!(mine["assignments"].as_array().unwrap().len(), xn("reviewer.items"));
        assert!(app.api("plan", json!({"action": "cancel", "review_ids": [x("reviewer.canceled.id")]})).is_err(), "no actions on own reviews");
        // Every journal of the Access page (the replay answers each with the same workspace), then back to this one.
        let every = app.api("load", json!({"include_all": true, "scope": "site"})).unwrap();
        let list = every["assignments"].as_array().unwrap();
        assert_eq!(list.len(), xn("reviewer.items") * 2 + xn("conferences.rows"), "TAC, L-CSS and a conference: {}", every["warnings"]);
        assert!(list.iter().any(|a| a["venue"] == x("conferences.first_name").as_str() && a["journal"] == format!("conf:{}", x("conferences.conf_id")).as_str()));
        // Journals without a reviewer workspace are skipped quietly; the second conference was not saved.
        let warnings = every["warnings"].as_array().unwrap();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(app.session.as_ref().unwrap().journal.as_ref().unwrap().code, "tac", "back in the journal open before");
        let other = every["assignments"].as_array().unwrap().iter().find(|a| a["journal"] != "tac").unwrap().clone();
        let inspectable = every["assignments"].as_array().unwrap().iter().find(|a| a["journal"] == other["journal"] && a["can_inspect"] == true).unwrap().clone();
        let h = app.api("my_history", json!({"review_id": inspectable["review_id"], "journal": inspectable["journal"]})).unwrap();
        assert!(!h["mine"].as_array().unwrap().is_empty() && h["inspection"].is_object(), "{h}");
        assert_eq!(app.session.as_ref().unwrap().journal.as_ref().unwrap().code, "tac", "back after an action in another journal");
        assert!(app.api("my_history", json!({"review_id": other["review_id"], "journal": "nosuch"})).is_err());
        // Without "Past reviews too", the conference's canceled reviews are left out.
        let current = app.api("load", json!({"include_all": false, "scope": "site"})).unwrap();
        assert!(current["assignments"].as_array().unwrap().iter().all(|a| !a["journal"].as_str().unwrap().starts_with("conf:")), "{}", current["assignments"]);
        // A conference in the journal menu, opened on its own.
        let code = format!("conf:{}", x("conferences.conf_id"));
        let st = app.state();
        let entry = st["journals"].as_array().unwrap().iter().find(|j| j["code"] == code.as_str()).cloned().expect("the conference is in the journal menu");
        assert_eq!(entry["name"], x("conferences.first_name").as_str());
        let st = app.api("journal", json!({"code": code})).unwrap();
        assert_eq!((st["roles"].as_array().unwrap().len(), st["roles"][0]["kind"].as_str()), (1, Some("reviewer")));
        app.api("role", json!({"command": st["roles"][0]["command"]})).unwrap();
        let conf_all = app.api("load", json!({"include_all": true})).unwrap();
        assert_eq!(conf_all["mode"], "reviewer");
        let rows = conf_all["assignments"].as_array().unwrap();
        assert_eq!(rows.len(), xn("conferences.rows"));
        assert!(rows.iter().all(|a| a["journal"] == code.as_str() && a["venue"] == x("conferences.first_name").as_str()));
        let h = app.api("my_history", json!({"review_id": rows[0]["review_id"], "journal": code})).unwrap();
        assert!(!h["mine"].as_array().unwrap().is_empty() && h["inspection"].is_null(), "{h}");
        let e = app.session.as_mut().unwrap().inspect_reviews(rows[0]["review_id"].as_str().unwrap()).unwrap_err().to_string();
        assert!(e.contains("does not offer"), "a canceled conference review has no reviews to show: {e}");
        let conf_now = app.api("load", json!({"include_all": false})).unwrap();
        assert_eq!(conf_now["assignments"].as_array().unwrap().len(), xn("conferences.rows") - xn("conferences.canceled"));
        assert_eq!(app.session.as_ref().unwrap().journal.as_ref().unwrap().code, code, "still in the conference");
        app.api("journal", json!({"code": "tac"})).unwrap();
        app.api("role", json!({"command": "AccessReviewerspace"})).unwrap();
        // Another site where a login and password are saved (the replay answers it with the same pages).
        let mut conf = creds::load_config();
        conf.logins.insert("ifac-sms.org".into(), "someone@example.org".into());
        creds::save_config(&conf).unwrap();
        unsafe { std::env::set_var("SHINSA_TEST_OTHER_PASSWORD", "x") };
        // "All sites": this site's rows at once, the other site's from a background read.
        let first = app.api("load", json!({"include_all": true, "scope": "all"})).unwrap();
        assert_eq!(first["pending"], true);
        assert_eq!(first["sites"][0]["reading"], true);
        assert!(first["assignments"].as_array().unwrap().iter().all(|a| a["site"] != "ifac-sms.org"));
        assert!(app.session_for("ifac-sms.org").err().unwrap().to_string().contains("still being read"));
        let mut both = first;
        for _ in 0..600 {
            both = app.api("progress", json!({})).unwrap();
            if both["pending"] == false {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(both["pending"], false);
        assert_eq!(both["sites"][0]["count"].as_u64().unwrap() as usize * 2, both["assignments"].as_array().unwrap().len());
        let rows = both["assignments"].as_array().unwrap();
        let ifac: Vec<&Value> = rows.iter().filter(|a| a["site"] == "ifac-sms.org").collect();
        assert_eq!(ifac.len() * 2, rows.len(), "the other site's rows are added: {}", both["warnings"]);
        assert!(ifac.iter().all(|a| !a["venue"].as_str().unwrap().is_empty()), "named after their journal");
        assert!(rows.iter().filter(|a| a["site"] != "ifac-sms.org").all(|a| a["site"] == app.session.as_ref().unwrap().site()));
        let theirs = ifac.iter().find(|a| a["can_inspect"] == true).unwrap();
        let h = app.api("my_history", json!({"review_id": theirs["review_id"], "journal": theirs["journal"], "site": "ifac-sms.org"})).unwrap();
        assert!(h["inspection"].is_object());
        assert!(app.parked.get("ifac-sms.org").is_some_and(|p| p.session.is_some()));
        assert_eq!(app.session.as_ref().unwrap().journal.as_ref().unwrap().code, "tac", "this site's session is untouched");
        // Loading again uses the other site's rows already read; Reload reads it again.
        let again = app.api("load", json!({"include_all": true, "scope": "all"})).unwrap();
        assert_eq!((again["pending"].clone(), again["assignments"].as_array().unwrap().len()), (json!(false), rows.len()));
        let fresh = app.api("load", json!({"include_all": true, "scope": "all", "refresh": true})).unwrap();
        assert_eq!(fresh["pending"], true);
        // Switching site: waits for that read, opens the site's login (no journal yet), keeps this one aside.
        let st = app.api("switch_site", json!({"site": "ifac-sms.org"})).unwrap();
        assert_eq!((st["site"].as_str(), st["logged_in"].as_bool()), (Some("ifac-sms.org"), Some(true)));
        assert!(st["journal"].is_null(), "opened from its Access page");
        assert!(st["sites"].as_array().unwrap().iter().all(|x| x["open"] == (x["host"] != "controls.papercept.net")));
        assert!(app.reviews.is_empty() && app.assignments.is_empty());
        // No background work right after a switch: it waits for the new list.
        let checked = app.last_check;
        assert!(app.entered.is_some() && app.last_watch.is_some());
        app.tick();
        assert_eq!(app.last_check, checked, "the automation did not run");
        let st = app.api("switch_site", json!({"site": "css.paperplaza.net"})).unwrap();
        assert_eq!((st["site"].as_str(), st["journal"]["code"].as_str(), st["role"]["kind"].as_str()), (Some("css.paperplaza.net"), Some("tac"), Some("reviewer")));
        let back = app.api("load", json!({"include_all": true, "scope": "all", "cached": true})).unwrap();
        assert_eq!(back["cached"], true, "the list shown before, at once");
        assert_eq!(back["assignments"].as_array().unwrap().len(), rows.len());
        // A site with no saved login: the page asks for it, nothing changes.
        let st = app.api("switch_site", json!({"site": "controls.papercept.net"})).unwrap();
        assert_eq!((st["need_login"].as_str(), st["site"].as_str()), (Some("controls.papercept.net"), Some("css.paperplaza.net")));
        // Automatic invitations of another site run with that site's login, from here.
        assert_eq!(app.in_order(["ifac-sms.org".to_string(), "css.paperplaza.net".to_string(), "ifac-sms.org".to_string()]), vec!["css.paperplaza.net", "ifac-sms.org"]);
        let mut store = Store::load();
        let paper = crate::model::Paper {
            id: x("paper.id"), number: format!("{}.1", x("paper.id")), reviews_cmd: format!("Reviews{}", x("paper.id").replace('-', "")),
            kind: String::new(), status: String::new(), received: String::new(), latest_decision: String::new(), next_due: String::new(),
            editor: String::new(), handled_by: String::new(), authors: String::new(), title: "T".into(), download_cmd: String::new(), tags: Vec::new(),
        };
        let sid = store.upsert(None, &paper, "tac", 1, 1, None, vec![("12345".into(), "Doe, Jane".into())]).unwrap();
        store.schedules.iter_mut().find(|s| s.id == sid).unwrap().site = "ifac-sms.org".into();
        store.save().unwrap();
        app.parked.get_mut("ifac-sms.org").unwrap().session = None;
        let pv = app.api("schedule_preview", json!({})).unwrap();
        let lines: Vec<&str> = pv["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
        assert!(!lines.is_empty() && lines.iter().all(|l| l.starts_with("IFAC: ")), "{lines:?}");
        assert!(app.parked.get("ifac-sms.org").is_some_and(|p| p.session.is_some()), "logged in there with the saved password, kept aside");
        assert_eq!(app.session.as_ref().unwrap().site(), "css.paperplaza.net");
        let mut store = Store::load();
        store.schedules.retain(|s| s.id != sid);
        store.save().unwrap();
        assert!(app.run_notes(None).unwrap().is_empty(), "no site notes turned on");
        conf.logins.remove("ifac-sms.org");
        creds::save_config(&conf).unwrap();
        for (_, p) in app.parked.drain() {
            p.session.map(|mut s| s.logout());
        }
        app.rows.clear();
        app.scope = Scope::Journal;

        // Switching back to the editor role from the reviewer workspace.
        app.api("role", json!({"command": "Access_597_4"})).unwrap();
        let loaded = app.api("load", json!({})).unwrap();
        assert_eq!(loaded["papers"].as_array().unwrap().len(), xn("papers"));
        // The replay only has the reviews pages of two papers; the others must be reported, not abort the load.
        assert_eq!(loaded["reviews"].as_array().unwrap().len(), xn("ui.reviews"));
        assert_eq!(loaded["warnings"].as_array().unwrap().len(), xn("ui.warnings"), "{}", loaded["warnings"]);
        // The thank-you notes on the site's list, counted for the menus.
        let counts = loaded["unthanked"].as_array().map(|a| a.iter().map(|n| n.as_u64().unwrap()).collect::<Vec<_>>()).unwrap();
        assert!(counts[0] >= 1, "{counts:?}");
        assert_eq!(app.api("automation_status", json!({})).unwrap()["unthanked"], loaded["unthanked"]);
        let offer = app.api("site_offer", json!({"kind": "review"})).unwrap();
        assert_eq!(offer["rows"].as_array().unwrap().len() as u64, counts[1]);

        // What was read is remembered for the track records and the calendar file.
        let site = app.session.as_ref().unwrap().site().to_string();
        let h = crate::history::History::load();
        assert_eq!(h.reviews.len(), xn("ui.reviews"));
        let first = &loaded["reviews"][0];
        let rec = h.record(&site, first["pin"].as_str().unwrap());
        assert!(rec.requests >= 1 && !rec.summary.is_empty(), "{rec:?}");
        let cal = app.api("calendar_file", json!({"write": true})).unwrap();
        assert_eq!(cal["places"], 7, "the reviewer lists of TAC, L-CSS and the conference on both sites, and the editor list: {cal}");
        let text = std::fs::read_to_string(cal["path"].as_str().unwrap()).unwrap();
        assert_eq!(text.matches("BEGIN:VEVENT").count() as u64, cal["count"].as_u64().unwrap());
        assert!(cal["count"].as_u64().unwrap() > 0 && text.contains("decision due"), "{cal}");
        // The background read for the alerts keeps the list as it was (nothing changed on the site).
        let rev = app.reviews_rev;
        app.watch().unwrap();
        assert_eq!((app.papers.len(), app.reviews.len(), app.reviews_rev), (xn("papers"), xn("ui.reviews"), rev + 1));
        assert!(crate::alerts::Alerts::load().started);

        // Refreshing one paper re-reads only its reviews and keeps the others.
        let of = |j: &Value, pid: &str| j["reviews"].as_array().unwrap().iter().filter(|r| r["paper_id"] == pid).count();
        let before = seen.lock().unwrap().len();
        let fresh = app.api("refresh_paper", json!({"paper_id": x("paper.id")})).unwrap();
        assert_eq!(fresh["reviews"].as_array().unwrap().len(), xn("ui.reviews"));
        assert_eq!(of(&fresh, &x("paper.id")), of(&loaded, &x("paper.id")));
        assert!(of(&fresh, &x("paper.id")) > 0);
        assert_eq!(fresh["reviews_rev"], rev + 2, "after the background read above");
        assert_eq!(app.api("automation_status", json!({})).unwrap()["reviews_rev"], rev + 2);
        assert!(seen.lock().unwrap().len() > before, "read from the site");
        assert!(app.api("refresh_paper", json!({"paper_id": "no-such-paper"})).is_err());
        // Two more logins at once (the replay keeps no state, so they stay apart).
        let t = app.api("test_logins", json!({})).unwrap();
        let lines: Vec<&str> = t["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
        assert!(lines.last().unwrap().contains("looks possible"), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("Time:")), "{lines:?}");
        // Connect: every site in use at once (the replay answers both), the last site used opens.
        app.api("logout", json!({})).unwrap();
        app.api("account_save", json!({"site": "ifac-sms.org", "login_id": "someone@example.org", "password": "", "use": true})).unwrap();
        app.api("account_save", json!({"site": "controls.papercept.net", "login_id": "", "use": false})).unwrap();
        let st = app.api("connect", json!({"viewer": false})).unwrap();
        assert_eq!((st["logged_in"].as_bool(), st["site"].as_str()), (Some(true), Some("css.paperplaza.net")), "{st}");
        assert_eq!(st["need_password"], json!([]));
        let sites = st["sites"].as_array().unwrap();
        assert!(sites.iter().filter(|x| x["used"] == true).all(|x| x["open"] == true), "{sites:?}");
        assert!(app.parked.get("ifac-sms.org").is_some_and(|p| p.session.is_some()));
        // Connect again: nothing to do, nothing changes.
        let again = app.api("connect", json!({})).unwrap();
        assert_eq!(again["site"], "css.paperplaza.net");
        // A site without a password is named, not an error, when another connects.
        app.api("logout", json!({})).unwrap();
        unsafe { std::env::remove_var("SHINSA_TEST_OTHER_PASSWORD") };
        let st = app.api("connect", json!({"passwords": {"css.paperplaza.net": "x"}})).unwrap();
        assert_eq!(st["logged_in"], true);
        assert_eq!(st["need_password"][0]["host"], "ifac-sms.org");
        app.api("logout", json!({})).unwrap();
        assert!(app.api("connect", json!({})).unwrap()["logged_in"] == false, "no password at all: asks for them");
        app.api("account_save", json!({"site": "ifac-sms.org", "login_id": "", "use": false})).unwrap();
        // Back to the editor workspace for what follows.
        app.api("connect", json!({"passwords": {"css.paperplaza.net": "x"}})).unwrap();
        app.api("journal", json!({"code": "tac"})).unwrap();
        app.api("role", json!({"command": "Access_597_4"})).unwrap();
        app.api("load", json!({})).unwrap();

        // PaperPlaza's letters as message templates, with Shinsa's placeholders.
        let letters = app.api("site_letters", json!({})).unwrap();
        let names: Vec<&str> = letters["templates"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["PaperPlaza: thanks for agreeing to review", "PaperPlaza: thanks for the review", "PaperPlaza: confirmation request", "PaperPlaza: review reminder"]);
        for t in letters["templates"].as_array().unwrap() {
            let body = t["body"].as_str().unwrap();
            assert!(body.starts_with("Dear %reviewername,") && !body.contains("%YOUR_") && !body.contains('\r'), "{body}");
            crate::templates::check(body).unwrap();
        }
        // What the site's thank-you page offers, with its letter.
        let offer = app.api("site_offer", json!({"kind": "accept"})).unwrap();
        assert!(offer["rows"].as_array().unwrap().iter().any(|r| r["review_id"] == x("thanks.review_id")));
        assert!(offer["letter"].as_str().unwrap().starts_with("Dear %YOUR_TITLE%"));
        // A template chosen as a letter must exist.
        crate::templates::Templates::defaults().save().unwrap();
        app.api("notes_save", json!({"thanks": {"accept": {"on": true}, "accept_letter": "Thank you for your review"}})).unwrap();
        assert!(app.api("notes_save", json!({"thanks": {"accept": {"on": true}, "accept_letter": "No such template"}})).is_err());

        // "PIN from" keeps only higher (more recent) PINs.
        let (paper, min) = (x("paper.id"), x("ui.candidates_min_pin"));
        let floor: u64 = min.parse().unwrap();
        let all = app.api("candidates", json!({"paper_id": paper, "limit": 10000})).unwrap();
        let young = app.api("candidates", json!({"paper_id": paper, "min_pin": min, "limit": 10000})).unwrap();
        let pins = |j: &Value| j["candidates"].as_array().unwrap().iter().map(|c| c["pin"].as_str().unwrap().parse::<u64>().unwrap()).collect::<Vec<_>>();
        let expect = pins(&all).into_iter().filter(|&p| p >= floor).count();
        assert!(expect > 0 && expect < pins(&all).len());
        assert!(pins(&young).iter().all(|&p| p >= floor));
        assert_eq!((young["matching"].as_u64(), pins(&young).len()), (Some(expect as u64), expect));
        let both = app.api("candidates", json!({"paper_id": paper, "min_pin": min, "q": x("paper.authors.affiliation_word")})).unwrap();
        assert!(pins(&both).iter().all(|&p| p >= floor));
        // Title filter: only the chosen kinds, and all of them.
        let group = |c: &Value| crate::model::title_group(c["title"].as_str().unwrap());
        let seniors = app.api("candidates", json!({"paper_id": paper, "titles": ["prof", "dr"], "limit": 10000})).unwrap();
        let list = seniors["candidates"].as_array().unwrap();
        let expect = all["candidates"].as_array().unwrap().iter().filter(|c| ["prof", "dr"].contains(&group(c))).count();
        assert!(expect > 0 && list.len() == expect && list.iter().all(|c| ["prof", "dr"].contains(&group(c))));
        assert_eq!(seniors["matching"].as_u64(), Some(expect as u64));

        // Reviewer marks: the list's ORCIDs, a "do not invite" mark hidden in the picker, the ORCID link.
        let everyone = app.api("candidates", json!({"paper_id": paper, "limit": 100000})).unwrap();
        let people = everyone["candidates"].as_array().unwrap().clone();
        let with_orcid: Vec<&Value> = people.iter().filter(|c| !c["orcid"].as_str().unwrap_or("").is_empty()).collect();
        assert!(!with_orcid.is_empty() && with_orcid.len() < people.len(), "the Request a Review list shows some ORCIDs");
        assert!(with_orcid.iter().all(|c| crate::marks::orcid(c["orcid"].as_str().unwrap()).is_some()));
        let (a, b) = (with_orcid[0]["pin"].as_str().unwrap().to_string(), with_orcid[1]["pin"].as_str().unwrap().to_string());
        let m = app.api("mark_save", json!({"pin": a, "name": "X", "tags": ["Retired"], "note": "n"})).unwrap();
        let mine = m["list"].as_array().unwrap().iter().find(|x| x["pin"] == a.as_str()).unwrap().clone();
        assert_eq!(mine["orcid"], with_orcid[0]["orcid"], "the ORCID is taken from the list read");
        assert_eq!(mine["blocking"], "Retired");
        assert!(app.api("mark_save", json!({"pin": a, "tags": ["Nope"]})).is_err());
        let after = app.api("candidates", json!({"paper_id": paper, "limit": 100000})).unwrap();
        assert_eq!(after["blocked_hidden"], 1);
        assert!(!after["candidates"].as_array().unwrap().iter().any(|c| c["pin"] == a.as_str()), "hidden in the picker");
        let shown = app.api("candidates", json!({"paper_id": paper, "limit": 100000, "show_blocked": true})).unwrap();
        assert!(shown["candidates"].as_array().unwrap().iter().any(|c| c["pin"] == a.as_str()) && shown["blocked_hidden"] == 0);
        // A mark made on another site with b's ORCID links b here.
        let m = app.api("mark_save", json!({"site": "other.example", "pin": "1", "orcid": with_orcid[1]["orcid"], "tags": ["Too slow"]})).unwrap();
        let site = app.session.as_ref().unwrap().site().to_string();
        assert_eq!(m["linked"][format!("{site}|{b}")], "other.example|1", "{}", m["linked"]);
        let m = app.api("mark_tags_save", json!({"tags": [{"old": "Retired", "name": "Emeritus", "block": true, "colour": "grey"}, {"old": "Too slow", "name": "Too slow", "block": false, "colour": "orange"}]})).unwrap();
        assert_eq!(m["list"].as_array().unwrap().iter().find(|x| x["pin"] == a.as_str()).unwrap()["tags"], json!(["Emeritus"]));
        app.api("mark_save", json!({"pin": a, "tags": []})).unwrap();
        let m = app.api("mark_save", json!({"site": "other.example", "pin": "1", "tags": []})).unwrap();
        assert!(m["list"].as_array().unwrap().is_empty());

        // Ranking: a tag that ranks lower (Too slow, the tags were changed above) takes 12 points and says why.
        let c0 = people.iter().find(|c| c["score"].as_u64().unwrap() >= 12).expect("a candidate at 12 or more").clone();
        let p0 = c0["pin"].as_str().unwrap().to_string();
        app.api("mark_save", json!({"pin": p0, "tags": ["Too slow"]})).unwrap();
        let up = app.api("candidates", json!({"paper_id": paper, "limit": 100000})).unwrap();
        let c1 = up["candidates"].as_array().unwrap().iter().find(|c| c["pin"] == p0.as_str()).unwrap().clone();
        assert!(c1["score"].as_i64().unwrap() == c0["score"].as_i64().unwrap() - 12 && c1["reasons"].as_array().unwrap().iter().any(|r| r == "moved down: marked “Too slow”"), "{c1}");
        app.api("mark_save", json!({"pin": p0, "tags": []})).unwrap();
        // Load: a limit of one open review flags anyone with an open request seen.
        assert!(up["load"].is_object());
        app.api("settings_save", json!({"invite_defaults": {"needed": 2, "at_once": 3, "no_answer_days": 7, "max_open": 1, "cooldown_days": 0}})).unwrap();
        let busy = app.api("candidates", json!({"paper_id": paper, "limit": 100000})).unwrap();
        for (pin, l) in busy["load"].as_object().unwrap() {
            assert_eq!(l["busy"].is_string(), l["open"].as_u64().unwrap() >= 1, "{pin}: {l}");
        }
        app.api("settings_save", json!({"invite_defaults": {"needed": 2, "at_once": 3, "no_answer_days": 7}})).unwrap();
        // Duplicates: listed with both PINs; a PIN cannot be the same as itself.
        let d = app.api("duplicates", json!({})).unwrap();
        assert!(d["list"].as_array().unwrap().iter().all(|x| x["a"] != x["b"]));
        assert!(app.api("mark_same", json!({"site": site, "main": a, "other": a, "same": true})).is_err());
        app.api("mark_same", json!({"site": site, "main": a, "other": b, "same": true})).unwrap();
        let m = app.api("marks", json!({})).unwrap();
        assert_eq!(m["same"][format!("{site}|{b}")], format!("{site}|{a}"));
        app.api("mark_same", json!({"site": site, "main": a, "other": b, "same": false})).unwrap();
        assert!(app.api("marks", json!({})).unwrap()["same"].as_object().unwrap().is_empty());

        // Needs you today: from the open list; search and acknowledgements from what is kept.
        let t = app.api("today", json!({})).unwrap();
        assert!(t["sources"].as_array().unwrap().iter().any(|s| s["current"] == true && s["role"] == "editor"), "{}", t["sources"]);
        assert!(t["items"].as_array().unwrap().iter().all(|i| ["ready", "overdue", "mine", "unanswered", "reviewers"].contains(&i["kind"].as_str().unwrap())));
        let number = app.papers[0].number.clone();
        let found = app.api("search_stored", json!({"q": number})).unwrap();
        assert!(found["results"].as_array().unwrap().iter().any(|r| r["kind"] == "paper" && r["number"] == number.as_str()), "{found}");
        assert!(app.api("search_stored", json!({"q": "x"})).is_err(), "two letters at least");
        // Reviews kept for searching: only once turned on; turning it off deletes them.
        let received = x("paper.received_review.id");
        app.api("review_text", json!({"review_id": received})).unwrap();
        assert_eq!(app.api("settings", json!({})).unwrap()["texts_bytes"], 0, "off at first: nothing kept");
        app.api("settings_save", json!({"keep_texts": true})).unwrap();
        let rt = app.api("review_text", json!({"review_id": received})).unwrap();
        let word = rt["review"]["answers"].as_array().unwrap().iter().flat_map(|a| a["answer"].as_str().unwrap().split_whitespace().map(String::from).collect::<Vec<_>>())
            .find(|w| w.len() >= 8 && w.chars().all(char::is_alphabetic)).expect("a long word in the review");
        let found = app.api("search_stored", json!({"q": word})).unwrap();
        assert!(found["texts"] == true && found["results"].as_array().unwrap().iter().any(|r| r["kind"] == "text" && r["review_id"] == received.as_str()));
        assert!(app.api("settings", json!({})).unwrap()["texts_bytes"].as_u64().unwrap() > 0);
        app.api("settings_save", json!({"keep_texts": false})).unwrap();
        assert_eq!(app.api("settings", json!({})).unwrap()["texts_bytes"], 0, "turned off: deleted");
        assert!(!app.api("search_stored", json!({"q": word})).unwrap()["results"].as_array().unwrap().iter().any(|r| r["kind"] == "text"));
        let ack = app.api("acknowledgements", json!({"year": 0})).unwrap();
        if let Some(y) = ack["years"].as_array().unwrap().first() {
            let ack = app.api("acknowledgements", json!({"year": y})).unwrap();
            assert!(ack["list"].as_array().unwrap().iter().all(|r| r["count"].as_u64().unwrap() >= 1));
            assert!(!ack["list"].as_array().unwrap().is_empty());
        }

        let (canceled, received, open) = (x("paper.canceled_review.id"), x("paper.received_review.id"), x("paper.open_review"));
        let plan = app
            .api("plan", json!({"action": "contact", "review_ids": [canceled], "subject": "IEEE-TAC {paper}: your review",
                                "message": "Dear {first},\nplease send your review of “{title}” by {due}.", "do_not_copy_me": true}))
            .unwrap();
        let item = &plan["items"][0];
        assert_eq!(item["subject"].as_str().unwrap(), format!("IEEE-TAC {paper}: your review"));
        let start = format!("Dear {},\nplease send your review of “{}", x("paper.canceled_review.first_name"), x("paper.title_start"));
        assert!(item["message"].as_str().unwrap().starts_with(&start), "{}", item["message"]);
        // Templates and placeholders: the live preview reads the review dates once.
        let t = app.api("templates", json!({})).unwrap();
        assert!(t["list"].as_array().unwrap().iter().any(|x| x["name"] == "Reminder: review overdue"));
        app.api("templates_save", json!({"signature": "Jane Doe", "list": t["list"]})).unwrap();
        let f = app
            .api("fill", json!({"review_id": received, "subject": "%journal %paper: thank you",
                                "message": "Dear %reviewerfirstname, received on %receiveddate (accepted %accepteddate, asked %requesteddate).\n%signature"}))
            .unwrap();
        assert_eq!(f["subject"].as_str().unwrap(), format!("IEEE-TAC {paper}.1: thank you"));
        assert_eq!(f["message"].as_str().unwrap(), format!("Dear {}, {}.\nJane Doe", x("paper.received_review.first_name"), x("paper.received_review.dates")));
        assert!(app.api("fill", json!({"review_id": received, "subject": "", "message": "Dear %reviwer"})).is_err(), "typos are refused");
        assert!(app.api("templates_save", json!({"signature": "", "list": [{"name": "x", "subject": "", "body": "%nope"}]})).is_err());

        let before = seen.lock().unwrap().len();
        let done = app.api("execute", json!({"plan_id": plan["plan_id"]})).unwrap();
        assert_eq!(done["results"][0]["ok"], true, "{}", done["results"][0]);
        assert!(seen.lock().unwrap()[before..].iter().any(|x| x.path.ends_with("contactreviewer.pl")));
        assert!(app.api("execute", json!({"plan_id": plan["plan_id"]})).is_err(), "a plan runs only once");

        let plan = app.api("plan", json!({"action": "cancel", "review_ids": [canceled, open]})).unwrap();
        assert!(plan["items"][0]["skip"].as_str().unwrap().contains("Canceled"));
        assert!(plan["items"][1]["skip"].is_null());
        let done = app.api("execute", json!({"plan_id": plan["plan_id"]})).unwrap();
        assert_eq!(done["results"][0]["ok"], false);
        assert_eq!(done["results"][1]["ok"], false, "replay serves the wrong details page, so the safety check must refuse");
        // With the message ticked: it is previewed, and a cancellation that fails sends nothing.
        let plan = app.api("plan", json!({"action": "cancel", "review_ids": [canceled, open], "notify": true,
                                          "subject": "%journal %paper: review no longer needed", "message": "Dear %reviewerfirstname, no longer needed."})).unwrap();
        assert!(plan["items"][0]["skip"].as_str().unwrap().contains("Canceled"));
        assert!(plan["items"][1]["message"].as_str().unwrap().ends_with(", no longer needed."), "{}", plan["items"][1]);
        assert!(app.api("plan", json!({"action": "cancel", "review_ids": [open], "notify": true, "message": ""})).is_err(), "an empty message is refused");
        let before = seen.lock().unwrap().len();
        let done = app.api("execute", json!({"plan_id": plan["plan_id"]})).unwrap();
        assert_eq!(done["results"][1]["ok"], false);
        assert!(!seen.lock().unwrap()[before..].iter().any(|x| x.path.ends_with("contactreviewer.pl") && String::from_utf8_lossy(&x.body).contains("SendMessage")));

        let plan = app.api("plan", json!({"action": "extend", "days": 14, "review_ids": [open]})).unwrap();
        let done = app.api("execute", json!({"plan_id": plan["plan_id"]})).unwrap();
        assert_eq!(done["results"][0]["message"], "New due date: October 13, 2026");
        assert!(app.api("plan", json!({"action": "extend", "days": 5, "review_ids": [open]})).is_err());
        // Telling the reviewer: the preview has the expected date, the message the one the site answered.
        let notice = |days: u32, message: &str| json!({"action": "extend", "days": days, "review_ids": [open], "notify": true,
                                                       "subject": "%journal %paper: new deadline", "message": message});
        assert!(app.api("plan", notice(14, " ")).is_err(), "an empty message is refused");
        assert!(app.api("plan", notice(14, "Now due %dedline")).is_err(), "typos are refused");
        let due = app.reviews.iter().find(|r| r.review_id == open).and_then(|r| r.due).unwrap();
        let plan = app.api("plan", notice(3, "Dear %reviewerfirstname, now due %deadline.")).unwrap();
        let expect = (due + chrono::Duration::days(3)).format("%B %-d, %Y").to_string();
        assert!(plan["items"][0]["message"].as_str().unwrap().ends_with(&format!("now due {expect}.")), "{}", plan["items"][0]);
        assert_eq!(plan["notify"], true);
        let before = seen.lock().unwrap().len();
        let done = app.api("execute", json!({"plan_id": plan["plan_id"]})).unwrap();
        let (r, m) = (&done["results"][0], done["results"][0]["message"].as_str().unwrap());
        assert_eq!(r["ok"], true, "{r}");
        assert!(m.starts_with("New due date: October 13, 2026. "), "{m}");
        let log = seen.lock().unwrap();
        let sent: Vec<String> = log[before..].iter().filter(|x| x.path.ends_with("contactreviewer.pl")).map(|x| String::from_utf8_lossy(&x.body).into_owned()).collect();
        if r["warn"] == true {
            // The replay may serve another review's details: then nothing is sent and the result says so.
            assert!(m.contains("NOT sent") && !sent.iter().any(|b| b.contains("SendMessage")), "{m}");
        } else {
            assert!(sent.iter().any(|b| b.contains("SendMessage") && b.contains("October 13, 2026")), "the message has the site's date");
        }
        drop(log);
        // The sending itself, on the review whose details page the replay serves
        // (the canceled one, taken as open here; the replay extends any review).
        let (state, due_open) = app.reviews.iter().find(|r| r.review_id == open).map(|r| (r.state.clone(), r.due)).unwrap();
        let saved = app.reviews.iter().find(|r| r.review_id == canceled).cloned().unwrap();
        let c = app.reviews.iter_mut().find(|r| r.review_id == canceled).unwrap();
        (c.state, c.due) = (state, due_open);
        let plan = app.api("plan", json!({"action": "extend", "days": 3, "review_ids": [canceled], "notify": true, "do_not_copy_me": true,
                                          "subject": "%journal %paper: new deadline", "message": "Dear %reviewerfirstname, now due %deadline."})).unwrap();
        assert!(plan["items"][0]["skip"].is_null(), "{}", plan["items"][0]);
        let before = seen.lock().unwrap().len();
        let done = app.api("execute", json!({"plan_id": plan["plan_id"]})).unwrap();
        let r = &done["results"][0];
        assert!(r["ok"] == true && r["warn"] == false, "{r}");
        let log = seen.lock().unwrap();
        let body = log[before..].iter().rev().find(|x| x.path.ends_with("contactreviewer.pl")).map(|x| String::from_utf8_lossy(&x.body).into_owned()).unwrap();
        assert!(body.contains("SendMessage") && body.contains("now due October 13, 2026."), "the message has the site's date");
        drop(log);
        if let Some(c) = app.reviews.iter_mut().find(|r| r.review_id == canceled) {
            *c = saved;
        }
        // Without "notify", nothing is sent.
        let before = seen.lock().unwrap().len();
        let plan = app.api("plan", json!({"action": "extend", "days": 3, "review_ids": [open], "message": "x"})).unwrap();
        app.api("execute", json!({"plan_id": plan["plan_id"]})).unwrap();
        assert!(!seen.lock().unwrap()[before..].iter().any(|x| x.path.ends_with("contactreviewer.pl")));
        // Until a date: the replay always answers the same date, so the steps must stop.
        let due = app.reviews.iter().find(|r| r.review_id == open).and_then(|r| r.due).unwrap();
        let until = (due + chrono::Duration::days(18)).format("%Y-%m-%d").to_string();
        let plan = app.api("plan", json!({"action": "extend", "until": until, "review_ids": [open]})).unwrap();
        assert!(plan["items"][0]["note"].as_str().unwrap().contains("14 + 3 + 1 days (3 extensions)"), "{}", plan["items"][0]);
        let done = app.api("execute", json!({"plan_id": plan["plan_id"]})).unwrap();
        let m = done["results"][0]["message"].as_str().unwrap();
        assert!(done["results"][0]["ok"] == true || m.contains("stopped"), "{m}");
        let past = (due - chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
        let plan = app.api("plan", json!({"action": "extend", "until": past, "review_ids": [open]})).unwrap();
        assert!(plan["items"][0]["skip"].as_str().unwrap().contains("already due"));
        let _ = std::fs::remove_dir_all(cfg);
    }
}

/// What a schedule has done so far (its last check time left out).
fn fingerprint(s: &scheduler::Schedule) -> Value {
    let mut v = serde_json::to_value(s).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.remove("last_check");
    }
    v
}
