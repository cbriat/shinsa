//! Texts kept for searching (Settings → Accounts & data, off unless turned
//! on): the reviews, the other reviews of papers you reviewed and the
//! archive items (decisions, letters, drafts, messages) Shinsa has shown you.
//! Only on this computer: never in a settings export, never sent anywhere.
//! Confidential comments to the editor are kept too, as the review showed them.

use crate::creds;
use crate::model::{ArchiveItem, Inspection, ReviewText};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Kept {
    /// "review" (a review you read as editor), "inspection" (the reviews of
    /// a paper you reviewed) or the archive item's kind ("decision",
    /// "draft", "email", "message", "other").
    pub kind: String,
    pub site: String,
    pub journal: String,
    pub paper_id: String,
    pub number: String,
    pub title: String,
    pub review_id: String,
    /// The reviewer, or who wrote the archive item.
    pub who: String,
    /// "Review by …", the archive item's description, …
    pub label: String,
    /// When it was written, if known ("2026-01-15 09:30"), else when read.
    pub when: String,
    pub text: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Texts {
    /// By "site|journal|kind|id".
    pub items: BTreeMap<String, Kept>,
}

fn path() -> std::path::PathBuf {
    creds::config_dir().join("kept-texts.json")
}

/// Whether Settings → Accounts & data keeps them.
pub fn on() -> bool {
    creds::load_config().keep_texts
}

pub fn size() -> u64 {
    std::fs::metadata(path()).map(|m| m.len()).unwrap_or(0)
}

pub fn forget() -> Result<()> {
    match std::fs::remove_file(path()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

/// Where a text was read and of which paper.
pub struct Place<'a> {
    pub site: &'a str,
    pub journal: &'a str,
    pub paper_id: &'a str,
    pub number: &'a str,
    pub title: &'a str,
}

impl Texts {
    pub fn load() -> Texts {
        std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        std::fs::create_dir_all(creds::config_dir())?;
        let tmp = path().with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(tmp, path())?;
        Ok(())
    }

    fn put(&mut self, id: &str, k: Kept) {
        if !k.text.trim().is_empty() {
            self.items.insert(format!("{}|{}|{}|{id}", k.site, k.journal, k.kind), k);
        }
    }

    /// A review read as editor (every answer of its form).
    pub fn review(&mut self, at: &Place, version: &str, r: &ReviewText) {
        let text = r.answers.iter().filter(|a| !a.answer.trim().is_empty()).map(|a| format!("{}\n{}", a.question.trim(), a.answer.trim())).collect::<Vec<_>>().join("\n\n");
        let label = format!("Review by {}{}", r.reviewer, if version.is_empty() { String::new() } else { format!(" (version {version})") });
        self.put(&r.review_id, Kept { kind: "review".into(), site: at.site.into(), journal: at.journal.into(), paper_id: at.paper_id.into(), number: at.number.into(),
                                       title: at.title.into(), review_id: r.review_id.clone(), who: r.reviewer.clone(), label, when: now(), text });
    }

    /// The reviews and decisions of a paper you reviewed (Inspect the reviews).
    pub fn inspection(&mut self, at: &Place, review_id: &str, i: &Inspection) {
        let mut parts = Vec::new();
        for v in &i.versions {
            parts.push(v.heading.clone());
            for r in &v.reviews {
                parts.push(format!("Reviewer {}{}{}\n{}", r.reviewer_no, if r.mine { " (you)" } else { "" },
                                   if r.recommendation.is_empty() { String::new() } else { format!(": {}", r.recommendation) }, r.comments.trim()));
            }
            parts.extend(v.decisions.iter().cloned());
        }
        let number = if i.number.is_empty() { at.number } else { &i.number };
        let title = if i.title.is_empty() { at.title } else { &i.title };
        self.put(review_id, Kept { kind: "inspection".into(), site: at.site.into(), journal: at.journal.into(), paper_id: at.paper_id.into(), number: number.into(),
                                    title: title.into(), review_id: review_id.into(), who: String::new(), label: "The reviews of a paper you reviewed".into(), when: now(),
                                    text: parts.join("\n\n") });
    }

    /// A paper's archive items (decision letters, drafts, messages, e-mails).
    pub fn archive(&mut self, at: &Place, items: &[ArchiveItem]) {
        for a in items.iter().filter(|a| a.error.is_empty()) {
            let text = a.fields.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| format!("{}\n{}", k.trim(), v.trim())).collect::<Vec<_>>().join("\n\n");
            let label = format!("{}{}", a.description, if a.version.is_empty() { String::new() } else { format!(" (version {})", a.version) });
            self.put(&format!("{}|{}", at.paper_id, a.id), Kept { kind: a.kind.into(), site: at.site.into(), journal: at.journal.into(), paper_id: at.paper_id.into(),
                                                                   number: at.number.into(), title: at.title.into(), review_id: String::new(), who: a.user.clone(), label,
                                                                   when: if a.stamp.is_empty() { now() } else { a.stamp.clone() }, text });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Answer, SharedReview, VersionReviews};

    #[test]
    fn kept_texts() {
        let at = Place { site: "s", journal: "J", paper_id: "26-1", number: "26-1.2", title: "T" };
        let mut t = Texts::default();
        let r = ReviewText { review_id: "9".into(), reviewer: "Doe, J.".into(), form: String::new(), attachments: Vec::new(),
                             answers: vec![Answer { question: "Comments to the author".into(), answer: "The observer gain is not tuned.".into() }, Answer { question: "Empty".into(), answer: " ".into() }] };
        t.review(&at, "2", &r);
        let k = &t.items["s|J|review|9"];
        assert_eq!((k.label.as_str(), k.text.as_str()), ("Review by Doe, J. (version 2)", "Comments to the author\nThe observer gain is not tuned."));
        let i = Inspection { number: String::new(), title: String::new(), authors: String::new(), current_version: String::new(), current_status: String::new(), kind: String::new(),
                             versions: vec![VersionReviews { heading: "Version 1".into(), decisions: vec!["Reject".into()],
                                                             reviews: vec![SharedReview { review_id: "1".into(), reviewer_no: "2".into(), recommendation: "Reject".into(), comments: "Weak.".into(), mine: true }] }] };
        t.inspection(&at, "77", &i);
        assert_eq!(t.items["s|J|inspection|77"].text, "Version 1\n\nReviewer 2 (you): Reject\nWeak.\n\nReject");
        let a = ArchiveItem { id: "5".into(), when: String::new(), stamp: "2026-01-15 09:30".into(), version: "1".into(), description: "Decision".into(), user: "Ed".into(),
                              kind: "decision", fields: vec![("Letter".into(), "Dear authors".into())], error: String::new() };
        let bad = ArchiveItem { id: "6".into(), error: "could not be read".into(), ..a.clone() };
        t.archive(&at, &[a, bad]);
        assert_eq!(t.items["s|J|decision|26-1|5"].when, "2026-01-15 09:30");
        assert_eq!(t.items.len(), 3, "an item that could not be read is not kept");
    }
}
