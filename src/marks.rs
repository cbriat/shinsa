//! Reviewer marks: your own tags and a note on a reviewer ("Retired",
//! "Non-responsive", …), kept only in this computer's settings folder (and in
//! a settings export); never sent to any site.
//!
//! A mark belongs to a PIN of one site, so it holds in every journal and
//! conference of that site. A person has another PIN on each site; their
//! ORCID, when a site shows it (the Request a Review list does), links them:
//! a mark follows its ORCID to the person's PIN on another site.
//!
//! Tags that block ("do not invite") hide the reviewer in the picker, leave
//! them unticked among the earlier reviewers and make the automatic
//! invitations skip them. The others are warnings; a tag can also move the
//! reviewer up or down in Find reviewers' ranking.
//!
//! Two PINs of one site can be the same person: once you say so, the second
//! one's mark, track record and load are those of the first.

use crate::creds;
use crate::model::Candidate;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_NOTE: usize = 2000;
pub const MAX_TAG: usize = 40;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Tag {
    pub name: String,
    /// "Do not invite".
    #[serde(default)]
    pub block: bool,
    /// One of COLOURS.
    #[serde(default)]
    pub colour: String,
    /// In Find reviewers: 1 moves the reviewer up, -1 down, 0 neither.
    /// None: the default of the tag's name (see `Tag::ranking`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<i8>,
}

impl Tag {
    pub fn ranking(&self) -> i8 {
        self.rank.unwrap_or(match self.name.as_str() {
            "Excellent" => 1,
            "Non-responsive" | "Superficial reviews" | "Too slow" => -1,
            _ => 0,
        })
        .clamp(-1, 1)
    }
}

pub const COLOURS: &[&str] = &["red", "orange", "yellow", "green", "blue", "purple", "grey"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Mark {
    pub site: String,
    pub pin: String,
    /// As last seen, to list the marks.
    pub name: String,
    /// "0000-0000-0000-0000", when a site showed it.
    #[serde(default)]
    pub orcid: String,
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: String,
    /// When last changed (yyyy-mm-dd).
    pub date: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Marks {
    pub tags: Vec<Tag>,
    /// By "site|pin".
    #[serde(default)]
    pub list: BTreeMap<String, Mark>,
    /// "site|pin" of a person seen with the ORCID of a mark on another PIN.
    #[serde(default)]
    pub linked: BTreeMap<String, String>,
    /// Every ORCID seen in a Reviewers list, by "site|pin" (for the load
    /// of a person on all sites, and to find duplicate PINs).
    #[serde(default)]
    pub orcids: BTreeMap<String, String>,
    /// "site|pin" → "site|pin": the same person (you said so), on the PIN
    /// that has the mark and the track record.
    #[serde(default)]
    pub same: BTreeMap<String, String>,
    /// Pairs "site|pin|pin" you said are not the same person.
    #[serde(default)]
    pub not_same: Vec<String>,
}

impl Default for Marks {
    fn default() -> Self {
        let t = |name: &str, block: bool, colour: &str| Tag { name: name.into(), block, colour: colour.into(), rank: None };
        Marks {
            tags: vec![
                t("Retired", true, "grey"),
                t("Deceased", true, "grey"),
                t("Non-responsive", false, "orange"),
                t("Superficial reviews", false, "yellow"),
                t("Too slow", false, "orange"),
                t("Excellent", false, "green"),
            ],
            list: BTreeMap::new(),
            linked: BTreeMap::new(),
            orcids: BTreeMap::new(),
            same: BTreeMap::new(),
            not_same: Vec::new(),
        }
    }
}

fn path() -> std::path::PathBuf {
    creds::config_dir().join("reviewer-marks.json")
}

pub fn key(site: &str, pin: &str) -> String {
    format!("{site}|{pin}")
}

/// An ORCID as the sites write it, or None.
pub fn orcid(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches("https://orcid.org/").trim_start_matches("http://orcid.org/");
    let b = s.as_bytes();
    let ok = b.len() == 19
        && b.iter().enumerate().all(|(i, c)| if i % 5 == 4 { *c == b'-' } else { c.is_ascii_digit() || (i == 18 && *c == b'X') });
    ok.then(|| s.to_string())
}

impl Marks {
    pub fn load() -> Marks {
        std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        std::fs::create_dir_all(creds::config_dir())?;
        let tmp = path().with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path())?;
        Ok(())
    }

    /// The mark of a PIN of `site`: its own, or (second value true) the one
    /// of the same person on another PIN, linked by their ORCID.
    pub fn of(&self, site: &str, pin: &str, orcid: &str) -> Option<(&Mark, bool)> {
        let k = self.main(&key(site, pin)).to_string();
        if let Some(m) = self.list.get(&k) {
            return Some((m, false));
        }
        let o = self.linked.get(&k).map(String::as_str).filter(|o| !o.is_empty()).or((!orcid.is_empty()).then_some(orcid))?;
        // Only another site's mark: on one site, a shared ORCID is a possible duplicate.
        self.list.values().find(|m| m.orcid == o && m.site != site).map(|m| (m, true))
    }

    /// The PIN that stands for this one ("site|pin"): the one you said is the
    /// same person, else itself.
    pub fn main<'a>(&'a self, k: &'a str) -> &'a str {
        self.same.get(k).map(String::as_str).unwrap_or(k)
    }

    /// Every (site, PIN) of the person with this PIN: itself, the PINs you
    /// said are the same person, and those of other sites with their ORCID.
    /// Two PINs of one site with one ORCID are only a suggestion (the sites
    /// hold some wrong ORCIDs): they count together once you say so.
    pub fn person(&self, site: &str, pin: &str, orcid_seen: &str) -> Vec<(String, String)> {
        let main = self.main(&key(site, pin)).to_string();
        let mut keys: Vec<String> = vec![main.clone()];
        keys.extend(self.same.iter().filter(|(_, m)| **m == main).map(|(k, _)| k.clone()));
        let o = orcid(orcid_seen).or_else(|| keys.iter().find_map(|k| self.orcids.get(k).or_else(|| self.linked.get(k)).cloned()))
            .or_else(|| self.list.get(&main).map(|m| m.orcid.clone()).filter(|o| !o.is_empty()));
        if let Some(o) = o {
            for (k, x) in self.orcids.iter().chain(self.linked.iter()) {
                if *x == o && !k.starts_with(&format!("{site}|")) {
                    let k = self.main(k).to_string();
                    if !keys.contains(&k) {
                        keys.push(k);
                    }
                }
            }
        }
        keys.sort();
        keys.dedup();
        keys.iter().filter_map(|k| k.split_once('|').map(|(s, p)| (s.to_string(), p.to_string()))).collect()
    }

    /// Say that two PINs of a site are (or are not) the same person. The
    /// first one's mark stays; the second one's tags and note join it.
    pub fn set_same(&mut self, site: &str, main: &str, other: &str, same: bool, today: &str) -> Result<()> {
        let ok = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit());
        if site.is_empty() || !ok(main) || !ok(other) || main == other {
            bail!("two different PINs are needed");
        }
        let (km, ko) = (key(site, main), key(site, other));
        let pair = pair_key(site, main, other);
        if !same {
            if self.same.get(&ko) == Some(&km) {
                self.same.remove(&ko);
            } else if self.same.get(&km) == Some(&ko) {
                self.same.remove(&km);
            }
            if !self.not_same.contains(&pair) {
                self.not_same.push(pair);
            }
            return Ok(());
        }
        if self.same.contains_key(&km) {
            bail!("PIN {main} already stands for another PIN; choose that one first");
        }
        self.not_same.retain(|p| *p != pair);
        // Whatever pointed to the second PIN now points to the first.
        for v in self.same.values_mut() {
            if *v == ko {
                *v = km.clone();
            }
        }
        self.same.insert(ko.clone(), km.clone());
        if let Some(o) = self.list.remove(&ko) {
            let m = self.list.entry(km).or_insert_with(|| Mark { site: site.into(), pin: main.into(), name: o.name.clone(), date: today.into(), ..Default::default() });
            for t in o.tags {
                if !m.tags.contains(&t) {
                    m.tags.push(t);
                }
            }
            if !o.note.is_empty() && !m.note.contains(&o.note) {
                m.note = if m.note.is_empty() { o.note } else { format!("{}\n{}", m.note, o.note) };
            }
            if m.orcid.is_empty() {
                m.orcid = o.orcid;
            }
            m.date = today.into();
        }
        Ok(())
    }

    /// The first tag of `m` that blocks invitations.
    pub fn blocking<'a>(&self, m: &'a Mark) -> Option<&'a str> {
        m.tags.iter().find(|t| self.tags.iter().any(|x| &x.name == *t && x.block)).map(String::as_str)
    }

    /// Why a PIN of `site` must not be invited, if it is marked so.
    pub fn blocked(&self, site: &str, pin: &str) -> Option<String> {
        let (m, linked) = self.of(site, pin, "")?;
        let t = self.blocking(m)?;
        Some(format!("marked “{t}” in your reviewer marks{}", if linked { " (same ORCID on another site)" } else { "" }))
    }

    /// Write, change or (no tags and no note) remove the mark of a PIN.
    pub fn set(&mut self, site: &str, pin: &str, name: &str, orcid_seen: &str, tags: &[String], note: &str, today: &str) -> Result<()> {
        if site.is_empty() || pin.is_empty() || !pin.chars().all(|c| c.is_ascii_digit()) {
            bail!("no reviewer PIN given");
        }
        let note = note.trim();
        if note.chars().count() > MAX_NOTE {
            bail!("a note is at most {MAX_NOTE} characters");
        }
        let mut chosen: Vec<String> = Vec::new();
        for t in tags {
            if !self.tags.iter().any(|x| &x.name == t) {
                bail!("unknown tag “{t}”");
            }
            if !chosen.contains(t) {
                chosen.push(t.clone());
            }
        }
        let k = self.main(&key(site, pin)).to_string();
        let pin = k.split_once('|').map(|(_, p)| p.to_string()).unwrap_or_else(|| pin.to_string());
        let pin = pin.as_str();
        if chosen.is_empty() && note.is_empty() {
            self.list.remove(&k);
            return Ok(());
        }
        let old = self.list.get(&k);
        let orcid = orcid(orcid_seen).or_else(|| old.map(|m| m.orcid.clone())).unwrap_or_default();
        let name = if name.trim().is_empty() { old.map(|m| m.name.clone()).unwrap_or_default() } else { name.trim().to_string() };
        self.list.insert(k.clone(), Mark { site: site.into(), pin: pin.into(), name, orcid, tags: chosen, note: note.into(), date: today.into() });
        self.linked.remove(&k);
        Ok(())
    }

    /// Replace the tags (each with the name it had before, empty for a new
    /// one): renamed tags are renamed in the marks, removed ones taken off.
    pub fn set_tags(&mut self, tags: &[(String, Tag)]) -> Result<()> {
        let mut names: Vec<&str> = Vec::new();
        for (_, t) in tags {
            let n = t.name.trim();
            if n.is_empty() || n.chars().count() > MAX_TAG {
                bail!("a tag needs a name of at most {MAX_TAG} characters");
            }
            if names.contains(&n) {
                bail!("two tags are called “{n}”");
            }
            if !COLOURS.contains(&t.colour.as_str()) {
                bail!("unknown colour “{}”", t.colour);
            }
            names.push(n);
        }
        let rename: BTreeMap<&str, &str> = tags.iter().filter(|(old, _)| !old.is_empty()).map(|(old, t)| (old.as_str(), t.name.trim())).collect();
        for m in self.list.values_mut() {
            m.tags = m.tags.iter().filter_map(|t| rename.get(t.as_str()).map(|n| n.to_string())).collect();
        }
        self.list.retain(|_, m| !m.tags.is_empty() || !m.note.is_empty());
        self.tags = tags.iter().map(|(_, t)| Tag { name: t.name.trim().into(), ..t.clone() }).collect();
        Ok(())
    }

    /// What a list of candidates of `site` tells: the ORCID of a marked PIN,
    /// and other PINs with the ORCID of a mark. True when something changed.
    pub fn learn(&mut self, site: &str, cands: &[Candidate]) -> bool {
        let mut changed = false;
        for c in cands {
            let Some(o) = orcid(&c.orcid) else { continue };
            let k = key(site, &c.pin);
            if self.orcids.get(&k) != Some(&o) {
                self.orcids.insert(k.clone(), o.clone());
                changed = true;
            }
            if let Some(m) = self.list.get_mut(&k) {
                if m.orcid != o {
                    m.orcid = o;
                    changed = true;
                }
                continue;
            }
            let marked = self.list.values().any(|m| m.orcid == o && m.site != site);
            if marked && self.linked.get(&k) != Some(&o) {
                self.linked.insert(k, o);
                changed = true;
            } else if !marked && self.linked.remove(&k).is_some() {
                changed = true;
            }
        }
        changed
    }
}

/// "site|low|high" for two PINs.
fn pair_key(site: &str, a: &str, b: &str) -> String {
    let (x, y) = if a.parse::<u64>().unwrap_or(0) <= b.parse::<u64>().unwrap_or(0) { (a, b) } else { (b, a) };
    format!("{site}|{x}|{y}")
}

impl Marks {
    /// Possible duplicates among `people` (site, PIN, name, e-mail) and the
    /// ORCIDs seen: two PINs of one site with the same ORCID or e-mail, not
    /// already said to be (or not to be) the same person. Each pair once,
    /// lower PIN first, with the reason.
    pub fn duplicates(&self, people: &[(String, String, String, String)]) -> Vec<(String, String, String, String)> {
        let mut by: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        for (k, o) in &self.orcids {
            if let Some((site, pin)) = k.split_once('|') {
                by.entry((site.to_string(), format!("ORCID {o}"))).or_default().push(pin.to_string());
            }
        }
        for (site, pin, _, email) in people {
            for e in email.split([',', ';', ' ']).map(|e| e.trim().to_lowercase()).filter(|e| e.contains('@')) {
                by.entry((site.clone(), format!("e-mail {e}"))).or_default().push(pin.clone());
            }
        }
        let mut out: Vec<(String, String, String, String)> = Vec::new();
        for ((site, why), mut pins) in by {
            pins.sort_by_key(|p| p.parse::<u64>().unwrap_or(0));
            pins.dedup();
            for i in 0..pins.len() {
                for j in i + 1..pins.len() {
                    let (a, b) = (&pins[i], &pins[j]);
                    let (ka, kb) = (key(&site, a), key(&site, b));
                    if self.main(&ka) == self.main(&kb) || self.not_same.contains(&pair_key(&site, a, b)) {
                        continue;
                    }
                    if !out.iter().any(|x| x.0 == site && x.1 == *a && x.2 == *b) {
                        out.push((site.clone(), a.clone(), b.clone(), why.clone()));
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(pin: &str, orcid: &str) -> Candidate {
        Candidate { pin: pin.into(), orcid: orcid.into(), ..Default::default() }
    }

    #[test]
    fn marks_tags_and_orcid_links() {
        let mut m = Marks::default();
        let tags = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(m.set("a.net", "123", "Doe, J.", "", &tags(&["Nope"]), "", "2026-12-23").is_err(), "unknown tag");
        assert!(m.set("a.net", "", "Doe, J.", "", &tags(&["Retired"]), "", "2026-12-23").is_err());
        m.set("a.net", "123", "Doe, J.", "", &tags(&["Retired", "Retired"]), "since 2025", "2026-12-23").unwrap();
        assert_eq!(m.list["a.net|123"].tags, ["Retired"]);
        assert!(m.blocked("a.net", "123").unwrap().contains("Retired"));
        assert!(m.blocked("a.net", "999").is_none());
        // Its ORCID is learnt from a list of the same site; another site's PIN with it is linked.
        assert!(m.learn("a.net", &[cand("123", "0000-0002-1825-009X"), cand("5", "bad")]));
        assert_eq!(m.list["a.net|123"].orcid, "0000-0002-1825-009X");
        assert!(m.of("b.org", "77", "").is_none());
        assert!(m.learn("b.org", &[cand("77", "0000-0002-1825-009X")]));
        assert!(!m.learn("b.org", &[cand("77", "0000-0002-1825-009X")]), "nothing new");
        let (mark, linked) = m.of("b.org", "77", "").unwrap();
        assert!(linked && mark.pin == "123");
        assert!(m.blocked("b.org", "77").unwrap().contains("same ORCID"));
        assert!(m.of("c.org", "1", "0000-0002-1825-009X").is_some_and(|(_, l)| l), "an ORCID given directly links too");
        // Another PIN of the same site with that ORCID is not linked (the sites hold some wrong ORCIDs).
        assert!(!m.learn("a.net", &[cand("456", "0000-0002-1825-009X")]) || m.of("a.net", "456", "").is_none());
        assert!(m.of("a.net", "456", "").is_none() && m.of("a.net", "456", "0000-0002-1825-009X").is_none());
        // A warning tag does not block.
        m.set("a.net", "124", "Roe, R.", "", &tags(&["Non-responsive"]), "", "2026-12-23").unwrap();
        assert!(m.of("a.net", "124", "").is_some() && m.blocked("a.net", "124").is_none());
        // Renaming a tag renames it in the marks; removing it removes marks left empty.
        let mut t: Vec<(String, Tag)> = m.tags.iter().map(|x| (x.name.clone(), x.clone())).collect();
        t[0].1.name = "Emeritus".into();
        t.retain(|(old, _)| old != "Non-responsive");
        m.set_tags(&t).unwrap();
        assert_eq!(m.list["a.net|123"].tags, ["Emeritus"]);
        assert!(!m.list.contains_key("a.net|124"));
        assert!(m.set_tags(&[(String::new(), Tag { name: "x".into(), block: false, colour: "pink".into(), rank: None })]).is_err());
        // No tags and no note: the mark goes.
        m.set("a.net", "123", "", "", &[], " ", "2026-12-23").unwrap();
        assert!(m.list.is_empty() && m.of("b.org", "77", "").is_none());
        assert_eq!(orcid("https://orcid.org/0000-0001-2345-6789").as_deref(), Some("0000-0001-2345-6789"));
        assert!(orcid("0000-0001-2345-678").is_none());
    }

    #[test]
    fn same_person_and_ranking() {
        let mut m = Marks::default();
        let tags = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(m.tags.iter().map(Tag::ranking).collect::<Vec<_>>(), [0, 0, -1, -1, -1, 1]);
        assert_eq!(Tag { name: "Excellent".into(), block: false, colour: "green".into(), rank: Some(0) }.ranking(), 0, "a rank set wins");
        // Two PINs of one site with one ORCID, and one e-mail shared by two others.
        m.learn("a.net", &[cand("10", "0000-0001-2345-6789"), cand("20", "0000-0001-2345-6789")]);
        let people = [("a.net".to_string(), "30".to_string(), "X".to_string(), "x@example.org".to_string()),
                      ("a.net".to_string(), "40".to_string(), "X".to_string(), "X@example.org; y@example.org".to_string())];
        let d = m.duplicates(&people);
        assert_eq!(d.iter().map(|x| (x.1.as_str(), x.2.as_str())).collect::<Vec<_>>(), [("10", "20"), ("30", "40")]);
        assert!(d[0].3.starts_with("ORCID") && d[1].3 == "e-mail x@example.org");
        // Not the same: not suggested again.
        m.set_same("a.net", "30", "40", false, "2026-12-24").unwrap();
        assert_eq!(m.duplicates(&people).len(), 1);
        // The same: the second PIN's mark joins the first; marking either changes the first's.
        m.set("a.net", "20", "Doe", "", &tags(&["Too slow"]), "late twice", "2026-12-24").unwrap();
        m.set_same("a.net", "10", "20", true, "2026-12-24").unwrap();
        assert!(m.duplicates(&people).is_empty());
        assert_eq!((m.list["a.net|10"].tags.clone(), m.list.contains_key("a.net|20")), (tags(&["Too slow"]), false));
        assert_eq!(m.of("a.net", "20", "").unwrap().0.pin, "10");
        m.set("a.net", "20", "", "", &tags(&["Excellent"]), "", "2026-12-24").unwrap();
        assert_eq!(m.list["a.net|10"].tags, ["Excellent"]);
        assert!(m.set_same("a.net", "20", "30", true, "2026-12-24").is_err(), "20 stands for 10");
        // The person: both PINs, and a PIN of another site with the ORCID;
        // not a third PIN of this site with the same ORCID (not said to be the same).
        m.learn("b.org", &[cand("7", "0000-0001-2345-6789")]);
        m.learn("a.net", &[cand("50", "0000-0001-2345-6789")]);
        let who = m.person("a.net", "20", "");
        assert_eq!(who, [("a.net".to_string(), "10".to_string()), ("a.net".to_string(), "20".to_string()), ("b.org".to_string(), "7".to_string())]);
        assert_eq!(m.person("a.net", "99", ""), [("a.net".to_string(), "99".to_string())]);
    }
}
