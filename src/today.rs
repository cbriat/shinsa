//! "Needs you today": what calls for you in every journal and site, from the
//! lists already read (the open one and the stored copies of the others).
//! Only reads; nothing is fetched or sent.

use crate::alerts::paper_version;
use crate::model::{Assignment, Paper, Review};
use chrono::NaiveDate;
use serde::Serialize;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Item {
    /// "ready", "overdue", "unanswered", "reviewers" or "mine".
    pub kind: &'static str,
    pub site: String,
    pub journal: String,
    pub paper_id: String,
    pub number: String,
    pub review_id: String,
    pub who: String,
    pub text: String,
    /// For the order within a kind (oldest first).
    pub since: Option<NaiveDate>,
}

/// The limits used: reviewers needed per paper and days an invitation may
/// stay unanswered (Settings → Invitations).
pub struct Limits {
    pub needed: usize,
    pub no_answer_days: i64,
}

fn lower(s: &str) -> String {
    s.to_lowercase()
}

fn days(n: i64) -> String {
    format!("{n} day{}", if n == 1 { "" } else { "s" })
}

/// One journal's papers and reviews (editor role). `scheduled`: papers with
/// active automatic invitations.
pub fn editor(site: &str, journal: &str, papers: &[Paper], reviews: &[Review], scheduled: &[String], lim: &Limits, today: NaiveDate) -> Vec<Item> {
    let mut out = Vec::new();
    let item = |kind, p: &Paper, r: Option<&Review>, text: String, since| Item {
        kind,
        site: site.into(),
        journal: journal.into(),
        paper_id: p.id.clone(),
        number: p.number.clone(),
        review_id: r.map(|r| r.review_id.clone()).unwrap_or_default(),
        who: r.map(|r| r.reviewer.clone()).unwrap_or_default(),
        text,
        since,
    };
    for p in papers {
        let st = lower(&p.status);
        // A paper with reviewers at work or waiting for its decision.
        let under_review = st.starts_with("under review");
        if !under_review && !st.starts_with("decision pending") {
            continue;
        }
        let v = paper_version(p);
        let own: Vec<&Review> = reviews.iter().filter(|r| r.paper_id == p.id && r.of_version(v)).collect();
        let live: Vec<&&Review> = own.iter().filter(|r| !lower(&r.state).starts_with("cancel") && !lower(&r.state).starts_with("declin")).collect();
        let received: Vec<&&&Review> = live.iter().filter(|r| crate::history::is_received(&r.state)).collect();
        let agreed = live.iter().filter(|r| lower(&r.state).starts_with("confirm") || crate::history::is_received(&r.state)).count();
        if !live.is_empty() && received.len() == live.len() && received.len() >= lim.needed {
            let last = received.iter().filter_map(|r| r.state_date).max();
            let n = received.len();
            let text = if n == 1 { "its review is in: ready for a decision".to_string() } else { format!("all {n} reviews are in: ready for a decision") };
            out.push(item("ready", p, None, text, last));
            continue;
        }
        for r in own.iter().filter(|r| r.is_open()) {
            let s = lower(&r.state);
            if let Some(due) = r.due.filter(|d| *d < today) {
                let late = (today - due).num_days();
                let rem = if r.reminders > 0 { format!(", {} reminder{} so far", r.reminders, if r.reminders == 1 { "" } else { "s" }) } else { String::new() };
                out.push(item("overdue", p, Some(r), format!("review {} late (due {}){rem}", days(late), due.format("%B %-d")), Some(due)));
            } else if s.starts_with("request") {
                if let Some(asked) = r.state_date.filter(|d| (today - *d).num_days() >= lim.no_answer_days) {
                    out.push(item("unanswered", p, Some(r), format!("no answer to the invitation for {}", days((today - asked).num_days())), Some(asked)));
                }
            }
        }
        if under_review && agreed < lim.needed {
            let auto = if scheduled.contains(&p.id) { " (automatic invitations are running)" } else { "" };
            let waiting = live.iter().filter(|r| lower(&r.state).starts_with("request")).count();
            let wait = if waiting > 0 { format!(", {waiting} invitation{} waiting for an answer", if waiting == 1 { "" } else { "s" }) } else { String::new() };
            out.push(item("reviewers", p, None, format!("{agreed} of {} reviewers agreed{wait}{auto}", lim.needed), None));
        }
    }
    out
}

/// Your own reviews (reviewer role): due within a week, overdue, or a
/// request still to answer.
pub fn mine(list: &[Assignment], today: NaiveDate) -> Vec<Item> {
    let mut out = Vec::new();
    for a in list {
        let s = lower(&a.state);
        let text = if s.starts_with("request") {
            Some(("an invitation to answer".to_string(), a.state_date))
        } else if s.starts_with("confirm") {
            a.due.and_then(|due| {
                let left = (due - today).num_days();
                if left < 0 {
                    Some((format!("your review is {} late (due {})", days(-left), due.format("%B %-d")), Some(due)))
                } else if left <= 7 {
                    Some((if left == 0 { "your review is due today".to_string() } else { format!("your review is due in {} ({})", days(left), due.format("%B %-d")) }, Some(due)))
                } else {
                    None
                }
            })
        } else {
            None
        };
        if let Some((text, since)) = text {
            let journal = if a.venue.is_empty() { a.journal.clone() } else { a.venue.clone() };
            out.push(Item { kind: "mine", site: a.site.clone(), journal, paper_id: a.submission_id.clone(), number: a.number.clone(), review_id: a.review_id.clone(), who: String::new(), text, since });
        }
    }
    out
}

/// In the order shown: kind, then oldest first.
#[cfg(test)]
pub fn sort(items: &mut [Item]) {
    let rank = |k: &str| ["ready", "overdue", "mine", "unanswered", "reviewers"].iter().position(|x| *x == k).unwrap_or(9);
    items.sort_by(|a, b| rank(a.kind).cmp(&rank(b.kind)).then(a.since.cmp(&b.since)).then(a.number.cmp(&b.number)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::parse_status;

    fn paper(id: &str, status: &str) -> Paper {
        Paper { id: id.into(), number: format!("{id}.1"), status: status.into(), ..Default::default() }
    }

    fn review(paper: &str, id: &str, status: &str) -> Review {
        let s = parse_status(status);
        Review { paper_id: paper.into(), review_id: id.into(), version: "1".into(), reviewer: format!("R{id}"), status_raw: status.into(), state: s.state, state_date: s.date, due: s.due, reminders: s.reminders, ..Default::default() }
    }

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    #[test]
    fn what_needs_you() {
        let papers = [paper("1", "Under review"), paper("2", "Decision pending"), paper("3", "Under review"), paper("4", "Accepted")];
        let reviews = [
            review("1", "a", "Confirmed on November 1, 2026**. Due on December 1, 2026"),
            review("1", "b", "Requested on December 1, 2026. Due on January 1, 2027"),
            review("1", "c", "Declined on November 2, 2026"),
            review("2", "d", "Received on December 20, 2026"),
            review("2", "e", "Received on December 22, 2026"),
            review("3", "f", "Requested on December 22, 2026. Due on January 22, 2027"),
            review("4", "g", "Confirmed on November 1, 2026. Due on December 1, 2026"),
        ];
        let lim = Limits { needed: 2, no_answer_days: 7 };
        let mut got = editor("s", "J", &papers, &reviews, &["3".to_string()], &lim, day(12, 24));
        sort(&mut got);
        let short: Vec<(&str, &str, &str)> = got.iter().map(|i| (i.kind, i.number.as_str(), i.text.as_str())).collect();
        assert_eq!(short, [
            ("ready", "2.1", "all 2 reviews are in: ready for a decision"),
            ("overdue", "1.1", "review 23 days late (due December 1), 2 reminders so far"),
            ("unanswered", "1.1", "no answer to the invitation for 23 days"),
            ("reviewers", "1.1", "1 of 2 reviewers agreed, 1 invitation waiting for an answer"),
            ("reviewers", "3.1", "0 of 2 reviewers agreed, 1 invitation waiting for an answer (automatic invitations are running)"),
        ]);
        let a = |state: &str| { let s = parse_status(state); Assignment { number: "9.1".into(), journal: "J".into(), state: s.state, state_date: s.date, due: s.due, ..Default::default() } };
        let m = mine(&[a("Confirmed on December 1, 2026. Due on December 28, 2026"), a("Confirmed on December 1, 2026. Due on January 28, 2027"),
                       a("Requested on December 20, 2026"), a("Received on December 2, 2026")], day(12, 24));
        assert_eq!(m.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["your review is due in 4 days (December 28)", "an invitation to answer"]);
    }
}
