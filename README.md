<p align="center">
  <img src="assets/icon/choices/enso.svg" width="128" height="128" alt="Shinsa icon: an ink-brush ensō circling a manuscript with a red seal, on cream">
</p>

<h1 align="center">Shinsa</h1>

<p align="center">
  <b>Your papers and reviews on PaperPlaza and PaperCept, in one place.</b><br>
  For associate editors and reviewers. A native Mac app written in Rust, with a browser version for Windows and Linux.
</p>

<p align="center">
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue?style=flat-square">
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-b7410e?style=flat-square">
  <img alt="Platforms: macOS, Windows, Linux" src="https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-555?style=flat-square">
  <img alt="Status: active development" src="https://img.shields.io/badge/status-active%20development-c0392b?style=flat-square">
  <a href="https://ko-fi.com/cbriat"><img alt="Support on Ko-fi" src="https://img.shields.io/badge/support-Ko--fi-ff5e5b?style=flat-square&logo=ko-fi&logoColor=white"></a>
</p>

Shinsa is a Mac app for **associate editors and reviewers** who work on
PaperCept journal sites: css.paperplaza.net (e.g. IEEE-TAC), ifac-sms.org
(e.g. Automatica) and controls.papercept.net. It shows all your papers and
review requests in one table, runs actions on many reviews at once, and keeps
papers supplied with reviewers automatically.

Shinsa is a personal tool and is not affiliated with PaperCept. It works with
your own account, on the same pages you use in the browser.

*Shinsa* (審査) is Japanese for the review of submissions. Until version 0.6
the app was called **Docket**: at its first start, Shinsa moves Docket's
settings folder, its passwords (Keychain, Windows Credential Manager or the
Linux keyring) and its open-at-login entry to its own name, so nothing has to
be set up again. Drafts and choices kept by the browser stay too. After
installing Shinsa.app, delete Docket.app.

## Features

- **One table** of every paper in your workspace and every review request:
  status, due date (red when overdue), reminders and recommendations, grouped
  by version. Filter, search, collapse papers, export to CSV.
- **Message many reviewers at once** through PaperPlaza's *Contact the
  reviewer*, with templates, placeholders and a live preview, so every
  message is archived with its submission.
- **Message the senior editor** of a paper through its *Contact* page.
- **Cancel** many review requests, or **extend** many deadlines, in one go.
- **Find reviewers**: your Reviewers list ranked against the paper's
  keywords, title and abstract, with possible conflicts of interest flagged
  and each reviewer's track record with you.
  You can also search the whole PIN database.
- **Invite** reviewers right away, or set up **automatic invitations** that
  invite the next name whenever someone declines or does not answer, until
  enough reviewers have accepted.
- **Revision check**: the previous round's decision letter and reviews next to
  the authors' response and the revised manuscript.
- **Decision drafts**: the reviews of the current version side by side, a
  suggested decision and PaperPlaza letter, your own report and letter
  templates, saved as a draft on PaperPlaza and, if you wish, e-mailed to the
  senior editor. Shinsa never executes a decision.
- **Site notes**: PaperPlaza's own thank-you notes, confirmation requests
  and overdue reminders, sent automatically or after your approval.
- **Calendar** (⇧⌘K): review and decision deadlines next to your own
  events from the Calendar app, a date picker that shows them wherever you
  choose a date, a calendar beside messages to look up and insert dates, and
  the deadlines as a calendar file (.ics) for any calendar app.
- **Needs you today** (⇧⌘T): one list, across every journal and site, of
  papers ready for a decision, overdue reviews, invitations without an
  answer, papers short of reviewers and your own reviews due soon.
- **Timeline and statistics** (⇧⌘L): each paper from submission to its
  decisions, the days to each decision round, decision outcomes, the
  reviewers' answer and review times, every reviewer's measures; CSV export.
- **Search stored data** (⇧⌘F): titles, abstracts, keywords, reviewers'
  names, your memos and marks, across every list Shinsa has kept, and (if
  you turn it on) the reviews and letters you opened.
- **Reviewer acknowledgements**: who sent you a review in a year, by
  journal, and a proof of review for one of them.
- **Settings** (⌘,): automation pause, check interval and sending hours,
  open at login, notifications, defaults, and an activity log of everything
  Shinsa sent by itself.
- **Read reviews and PDFs**: the manuscript, the reviews with their
  attachments, and, as a reviewer, the other reviews of papers you reviewed.
- **Reviewer role**: the reviews requested from you, in one journal or in all
  journals and conferences; accept or decline invitations and write, save and
  submit reviews on the journal's own form; each paper's history and
  notifications for your deadlines.
- **Menu-bar icon** with a summary and the everyday commands, and native
  menus for everything else.
- **Viewer mode** for trying Shinsa safely: nothing is ever sent.

## Requirements

- macOS 12 or later (built and tested on Apple silicon).
- Windows 10 or 11 (64-bit), or Linux (x86-64, glibc 2.35+), beta: the browser
  version (see *Windows and Linux*).
- To build: [Rust](https://rustup.rs) 1.90 or later and the Xcode command
  line tools (`xcode-select --install`).
- An account on one of the PaperCept sites above, with an Associate Editor
  or Reviewer role in a journal.

## Build and install

```sh
git clone https://github.com/cbriat/shinsa.git
cd shinsa
scripts/make-signing-cert.sh                  # once: a certificate to sign Shinsa with
scripts/build-app.sh                          # builds target/Shinsa.app
ditto target/Shinsa.app /Applications/Shinsa.app
```

`make-signing-cert.sh` creates a self-signed certificate, "Docket Code
Signing" (named before Shinsa got its name), in your login keychain. Builds signed with it keep the same identity,
so the Keychain's *Always Allow* stays valid after a rebuild. Without it the
app is signed ad hoc, and macOS asks again after each rebuild. Keep the
certificate (Keychain Access can export it to another Mac).

Or download `Shinsa-<version>-macOS-arm64.zip` from the
[Releases](https://github.com/cbriat/shinsa/releases) page (Apple silicon),
unzip it and move Shinsa.app to Applications.

The app is not signed by an Apple developer certificate. On another Mac,
macOS blocks it the first time: open it once, then go to System Settings →
Privacy & Security and click *Open Anyway* (on macOS 14 and earlier,
right-click → *Open* also works). The first time Shinsa needs your saved
passwords, macOS asks whether Shinsa may use them; answer *Always Allow*. All
the passwords are in one Keychain entry, so it asks once, not once per site.
Releases from 0.5.1 on are signed with the same certificate, so the answer
stays valid after an update. Passwords saved by an earlier version, one entry
per site, are moved into the single entry when first used: macOS asks once
more for each of them, that one time.

### Windows and Linux (beta)

Download `Shinsa-<version>-Windows-x64.zip` or
`Shinsa-<version>-Linux-x64.tar.gz` from the
[Releases](https://github.com/cbriat/shinsa/releases) page and unpack it.
Shinsa opens in your browser. The README.txt inside explains the rest.

- **Windows**: double-click `shinsa.exe`. It runs in the background with an
  icon near the clock (click it to open Shinsa in the browser; right-click
  for the automation status, *Pause All Automation* and *Quit Shinsa*).
  Starting `shinsa.exe` again opens the browser on the copy already running.
  When Shinsa is already open in a browser tab, the icon brings that browser
  window forward instead (if Shinsa is the tab shown in it); otherwise the new
  tab shows the list the open tab already read, without reading PaperPlaza
  again, and the older tab steps aside.
  *Open Shinsa at login* (Settings → General) adds it to Windows' startup
  list; with automatic connection on, it connects by itself, so automatic
  invitations and site notes run in the background as on the Mac.
- **Linux**: run `./shinsa/shinsa` and keep the terminal open while you work.

What differs from the Mac app: no windows of its own; no notifications or
calendar events (the calendar shows the deadlines); on Linux no icon and no
open at login.

|                 | Windows                     | Linux                         |
|-----------------|-----------------------------|-------------------------------|
| Settings        | `%APPDATA%\Shinsa`          | `~/.config/shinsa`            |
| Saved passwords | Windows Credential Manager  | system keyring (GNOME Keyring, KWallet) |
| Downloaded PDFs | `%LOCALAPPDATA%\Shinsa\files` | `~/.cache/shinsa/files`        |

On Windows the program is not signed: SmartScreen asks once (*More info* →
*Run anyway*). On Linux it can also be built from source: install
[Rust](https://rustup.rs) and a C compiler, then `cargo build --release`.

Both are built by GitHub Actions on Windows and Ubuntu machines
(`.github/workflows/builds.yml`) on every push, and attached to each release
when it is published.

## Getting started

Shinsa runs in two ways, with the same features and the same settings:

- **Shinsa.app** (or `shinsa app` from a terminal): its own windows. The
  reviewer picker, the message window, the reviews you read, paper details
  and PDFs each open in a separate window that you can move, resize and keep
  next to the main list. Each kind of window reopens where you left it.
- **In a web browser**: run `shinsa` from a terminal (or `shinsa
  --no-browser` to only print the link). The same features open as dialogs
  in the page.

The start screen lists the three sites (IEEE CSS PaperPlaza, IFAC,
PaperCept). Tick the ones you use and give your login on each (PIN, login
alias or e-mail, and the password, as on the site itself; each site has its
own accounts). Passwords can be saved in the macOS Keychain (one entry for every site).
**Connect** logs in to every ticked site at once and opens the site, journal
and role you used last (the journal and role are remembered per site). The
same accounts are in Settings → Accounts & data, where each can be saved,
tested (one login, then out) or have its password forgotten, and where
*Connect automatically when Shinsa starts* skips the start screen. A site
that could not connect is marked "not connected" in the Site menu; choosing
it tries again, asking for the password if none is saved. *Disconnect* logs
out of every site.

**Viewer mode** (a checkbox on the start screen) is for trying Shinsa safely.
Only requests that open pages are sent to the site; anything that would send,
cancel or change something is refused inside Shinsa before it reaches the
site. A *Viewer mode* badge is shown while it is on.

## Using Shinsa

### The table

Each paper is followed by its review requests: reviewer, review number,
status, due date, reminder marks (`*`) and recommendation. Reviews are
grouped by round, newest first: "Version 2 · current", "Version 1", then
"Previous submission 25-1234 · version 1" for the reviews PaperPlaza lists
under an earlier submission of the same paper. Older rounds are greyed out,
start collapsed (click + beside "Version 1" to show its reviews; searching
shows them all) and never count for automatic invitations. What you open or
close is remembered. Each version keeps its line, with its number of reviews,
even when the status filter hides all of them; opened, it says so and offers
*Show all reviews*.

Filter by status (for example *Requested, confirmed or received*, which
leaves out canceled and declined requests, or *Queued, requested, confirmed
or received*, which also shows the names waiting in automatic invitations),
search by reviewer, paper or
title, and tick reviews to act on them (once a message, reminder, thanks,
extension or cancellation has gone through, those reviews are unticked; the
ones that failed stay ticked). Next to each status date, *reminded* (or
*reminded 2×*) counts PaperPlaza's reminder marks and the confirmation
requests in the paper's log, *1 message* the messages the log records (point at
them for the dates and subjects), and *thanked* repeats PaperPlaza's mark. The
log is read for papers with an open review. The search and filter bar and the
column titles stay at the top while you scroll. Every paper stays listed whatever the
status filter (it says when the filter hides its reviews); a search shows only
the papers that match. The − / + button at the left of a paper hides or shows its reviews
(the one in the header does it for every paper); this is remembered per
journal. *Export CSV* saves what is shown.

Right-click a paper for: the manuscript (PDF), its details and abstract, the
submitted reviews, *Find reviewers and invite…*, *Message the senior
editor…*, selecting its reviews, and reminding, messaging or extending its
open reviews. Right-click a review for what fits its status: a reminder,
extend or cancel (open requests), the review and its attachments (received
reviews), undo the cancellation (canceled requests), PaperPlaza's own notes
that apply, its details, the reviewer's details, and message. With several
reviews selected, each action says how many of them it applies to. *Reviewer
details…* (also on queued names) shows the reviewer's entry in the PIN
database: title, name, PIN, affiliation, e-mail addresses, keywords, whether
they are on your Reviewers list, their reviews in the table, their track
record, the automatic invitations that list them and your memos about them.

The **track record** is what Shinsa has seen of that reviewer's requests on
the site, in every journal and also for papers no longer in your workspace:
requests, reviews received, declined and canceled, how many came after the
due date and by how much, the time from agreeing to reviewing, reminders per
review and extended deadlines, then each request. Shinsa remembers every
review request it reads from the time you install this version (tick *Papers
with any status* once to take in older papers too); PaperPlaza drops a
review's due date once it is received, so lateness is known for reviews Shinsa
saw while they were open. *Find reviewers* shows the same summary under each
name ("With you: …").

The track record also gives how fast the reviewer answers a request (median
days from the request to agreeing or declining, from the paper's Log),
requests left unanswered (canceled with no answer), the share of reviews on
time, and a **timeliness grade** from A (best) to E: the weighted mean of
the share of reviews received by their due date (weight 4), the days to
answer (2.5; 2 days or less is best, 14 or more worst), the requests not
left unanswered (2) and the reminders per review (1.5; none is best, 3 or
more worst), over what is known. It is given once two requests are
finished and the share on time or the days to answer is known.

**Timeline** (button above the table, or ⇧⌘L) shows, in its own window,
each paper of the list from its submission to today or its latest decision:
a bar coloured by phase (finding reviewers: until the second reviewer
agrees; under review: until the last review is in; waiting for the
decision; with the authors, between a decision and the next version), each
decision marked ⚑ with its wording, and, for an accepted paper, the final
files until PaperPlaza forwards the paper to the publisher (★), the last
step it records. These dates come from the paper's Log; until it is read,
from the review list (then an earlier version's decision is not placed and
the time up to the next version is hatched). Click a paper for a line per
reviewer: asked, confirmation requests, agreed or declined, due date (and
the first one if extended), review reminders, received (red when late). Tick *Papers with any status* first to include
past papers. *Statistics* gives the median days (and the middle half) from
submission to the first decision, to the second, third (and so on) and to the
final decision, to the publisher, from acceptance to the publisher, of each
phase, the reviewers' answers and review times, lateness, invitations
agreed, declined or unanswered and requests per version, by year of
submission. Below it, *Decisions* counts each kind of decision (as
PaperPlaza words it, e.g. "Accepted without changes as Technical Note") at
the first, second and later decisions and as the final decision, with its
share; interim decisions ("Returned to author - for clarification") count as
a round. *Reviewers* lists every reviewer seen on the site, every journal,
with their measures and grade (also the median review time, from agreeing to
the review, and when they were last asked), sorted by any column. *Export
CSV* saves what the open tab shows (Papers: one row per paper with each
decision, its date and the days to it) in Downloads.

For the dates, the window reads each paper's Log page from PaperPlaza, one
paper after the other while you look (*Stop* keeps what was read). A Log is
kept on this computer and read again only when the paper has changed or is
still open (at most once a day), so the first opening takes longest.

**Notifications** (macOS; Settings → General): when a review comes in, when an
open review passes its due date (again after an extension), and when all the
reviews of a paper's current version are in. For these, Shinsa reads the open
journal's list again at each check (Settings → Automation; the reviews of
papers with an open review, plus new or changed papers) while it is logged in
as an editor, and the table updates by itself. What is already the case the
first time Shinsa looks is not announced; each event is announced once.

**Hover cards.** Rest the pointer on a reviewer's name or a paper's title (in
the table, Today, search results and the Timeline) for a short card: for
reviewers your memo, your marks and their track record with you (and, if you
choose, their open reviews with you and this review's dates); for papers the
authors, the review tally, the decision date and your memos (and, if you
choose, tags, automatic invitations, keywords and the abstract once read).
Settings → General → *On hover* chooses what is shown; unticking everything
turns the cards off. The cards only use what is on this computer: hovering
never asks PaperPlaza anything.

*Add a memo…* (right-click a review or a queued name) keeps a note for yourself
about that reviewer on that paper, e.g. "said they will submit by Friday". It
shows in gray at the top of the row's right-click menu, a ✎ after the name
shows there is one (point at it to read it), and the search box finds memo
text. *Edit the memo…* changes or removes it. Memos stay on this computer
(and in a settings export); they are never sent to PaperPlaza.

**PaperPlaza's tags.** The tags you put on papers on the site (a coloured box
with a short label) show after each paper's title. Right-click a paper →
*Tags…* shows each tag with its memo and who can see it, and creates,
changes or deletes tags on PaperPlaza: a label of at most 12 characters, a
colour, an optional memo of at most 250 characters, always seen by you only
("My eyes only"). Tags others can see are changed on the site itself. After
saving, Shinsa reads the list again to check the change is there. Settings →
General → Table → *Show PaperPlaza's tags on papers* hides them (and the menu
item).

*Refresh* under a paper's title (or right-click → *Refresh this paper*) reads
only that paper's reviewers again from PaperPlaza, without reloading the whole
list. Shinsa also does this by itself when the *Find reviewers and invite…*
window closes, after invitations are sent, and when automatic invitations
change a paper shown (the list updates within a minute).

### Messages to reviewers

One message is sent per review, through PaperPlaza's *Contact the reviewer*
page, so it is archived with the submission. You can add Cc addresses, an
attachment (under 5 MB) and the archive options.

- **Templates** (*Edit templates…* in the message window): six to start from
  (overdue reminder, reminder before the deadline, invitation not answered,
  thank you, deadline extended, review no longer needed). Edit, add,
  duplicate or delete them, and set your signature.
- **Placeholders**, filled in for each reviewer: `%reviewerfirstname`
  `%reviewerlastname` `%reviewername` `%reviewerpin` `%reviewernumber`
  `%paper` `%paperid` `%title` `%authors` `%version` `%papertype`
  `%paperstatus` `%decisiondue` `%journal` `%reviewid` `%status` `%deadline`
  `%daysleft` `%daysoverdue` `%delay` `%reminders` `%requesteddate`
  `%accepteddate` `%receiveddate` `%canceleddate` `%lastreminderdate`
  `%today` `%signature`. Click one to insert it. Dates of requests,
  acceptances, reviews and reminders are read from each review's *Review
  Details* page, only when a message uses them. A misspelt placeholder is
  refused instead of being sent as written.
- **Live preview** beside the message shows the e-mail as one chosen
  reviewer will receive it; then every message is shown before anything is
  sent.
- **Reminders**: right-click a reviewer → *Send a reminder…*, or a paper →
  *Remind the open reviewers…*. The message window opens with the fitting
  template (overdue, due soon, or invitation not answered).
- **Remind overdue reviewers / nudge unanswered invitations** (Reviews menu
  or the menu-bar icon): selects the confirmed reviews that are overdue, or
  the invitations of the current version that nobody has answered, and opens
  the message window with the fitting template.

### Messages to the senior editor

Right-click a paper → *Message the senior editor…*. Shinsa opens the paper's
*Contact* page on PaperPlaza and lists its handlers (the senior editor and
you). The senior editor is ticked; the subject is the site's default, and the
message starts with a greeting and your signature. You can add Cc addresses,
an attachment and the archive options. The whole message is shown before it
is sent, and it is archived with the submission. Only the handlers listed on
that page can be chosen.

### Cancel and extend

- **Cancel review requests**: Shinsa reads the status back to confirm each
  cancellation. Nothing is e-mailed unless you tick *E-mail the reviewers
  that the request is canceled* (unticked each time): then, after each
  cancellation that works, a message goes through *Contact the reviewer*,
  from the template “Review no longer needed” or another one, shown in the
  preview first. PaperPlaza's own *Send review cancellation notice* is not
  used (see *Limitations*).
- **Undo a cancellation** (right-click a canceled request → *Undo the
  cancellation…*): the request is made active again with PaperPlaza's own
  *Cancel or uncancel the review request*, and Shinsa reads the status back
  to confirm it. Nothing is e-mailed; use *Message…* afterwards if needed.
- **Extend deadlines** by one of the site's extensions (1, 3, 7, 10, 14, 21
  or 28 days), or **until a date** you click on the calendar, which shows
  your events and the other deadlines of each day. PaperPlaza only offers
  those extensions, so for another date Shinsa makes several in a row with
  the site's own *Extend the deadline* function, as you would by hand (18
  days = 14 + 3 + 1). The preview shows the steps for each review. After
  each step Shinsa reads the new date PaperPlaza answers and continues from
  it; if the site does not move the deadline as expected, it stops and says
  where the deadline is. Reviews already due on or after the date are
  skipped, and the date can be at most 120 days after the current one.
- **Tell the reviewers about the new deadline** (a tick box in the Extend
  window, ticked at first if you choose so in *Settings → Messages*): after
  each extension that works, Shinsa sends a message through PaperPlaza's
  *Contact the reviewer*, like *Message…*, from the template “Deadline
  extended” or another one. `%deadline` is the new due date PaperPlaza
  answers; the preview shows each message with the expected date first. If
  an extension fails, no message is sent; if the message fails, the result
  says the deadline was extended but the reviewer was not told.

Canceled and received reviews are skipped.

### Finding and inviting reviewers

*Find reviewers and invite…* on a paper opens a window with:

- **Reviewers of earlier versions** (revised or resubmitted papers): the
  reviewers PaperPlaza lists under *Current and Past Reviewers*, with what they
  did on each earlier version (those who sent a review first). *Add* puts one in
  the invitation order, *Add the N who sent a review* adds them all; they are
  invited from that list, so they need not be on your Reviewers list. Under the
  title of a revised paper whose earlier reviews came in and that has no
  reviewer yet, the link reads *Re-invite earlier reviewers or find others…*.
- **Recommended reviewers**: every name in your Reviewers list gets a score
  from 0 to 100, computed on your computer (nothing is sent anywhere). 70%
  comes from the paper's keywords they share (rare keywords count more) and
  30% from words shared between the paper's title, keywords and abstract and
  their keywords. Your reviewer marks and the timeliness grade then move a
  name up or down: 12 points for each tag set to rank higher or lower (at
  most 20 either way; *Excellent* higher, *Non-responsive*, *Superficial
  reviews* and *Too slow* lower at first) and 8 or 4 points for a grade of A
  or B (−4 or −8 for D or E). The reasons are shown. Possible conflicts of
  interest (an author, or the same affiliation as an author) are flagged and
  listed last. Under each name: how many reviews they have open with you and
  when you last asked them, on every site (orange when automatic
  invitations would pass over them, see *Busy reviewers* below); adding such
  a name asks first.
  Filter by name, affiliation, keyword or PIN. *PIN from* keeps only people
  with that PIN or a higher one: PINs are given in order of registration, so
  a high PIN usually means a younger researcher. *Title* keeps only people
  who gave that title on PaperPlaza (Prof., Dr., Mr., Ms. or Mrs.; each
  person's title is shown next to the name).
- **The whole PIN database**: search by keywords (with AND, OR, NOT), surname,
  e-mail, affiliation or PIN. People found who are not on your Reviewers list
  are ranked with the others and can be added to it in one click (Shinsa runs
  PaperPlaza's own *Add to list*).
- **Invitation order**: drag a name by its handle (⋮⋮) to move it up or down
  (or focus the handle and press ↑ or ↓); ✕ removes it. *Save changes* keeps
  the new order. Closing the window with unsaved changes (Close, Escape or the
  window's close button) asks whether to save them; in a browser, closing or
  reloading the tab warns first.
- **Invite now**: sends the invitations right away to the names you tick in
  the order (*Tick all* ticks every name not yet invited), or, with none
  ticked, to every name not yet invited, as *Request a Review* →
  *Next* → *Send* does, with PaperPlaza's cover letter. You can set the
  deadline (default: the site's), attach the manuscript and get a copy.
  People not yet on your Reviewers list are added to it first. Each
  invitation is confirmed by finding the reviewer on the paper's *Manage
  Reviews* page.

### Reviewer marks

Your own tags and a note on a reviewer: *Retired*, *Deceased*,
*Non-responsive*, *Superficial reviews*, *Too slow*, *Excellent* to start
with (Reviews → Reviewer Marks… → *Edit the tags…* to rename, add, remove or
recolour them). Kept only on this computer and in a settings export; never
sent to any site.

- **Mark a reviewer**: right-click them → *Mark reviewer…* in the main table,
  the reviewer picker or the Timeline's Reviewers tab. The tags then show
  after their name in the table, the picker and the reviews window.
- **“Do not invite” tags** (Retired and Deceased at first): the picker hides
  those reviewers (*show the N marked “do not invite”* brings them back),
  *Add the N who sent a review* leaves them out, adding one asks first, and
  automatic invitations skip them (and take them back if the mark changes).
  Other tags are warnings only.
- **Across sites**: a mark belongs to a PIN of one site, so it holds in all
  its journals and conferences. Your Reviewers list on *Request a Review*
  shows each person's ORCID: through it, a mark follows the person to their
  PIN on another site (shown with ⇄). Two PINs of one site with the same
  ORCID are not linked by themselves (the sites hold some wrong ORCIDs, even
  between different people): they are listed under *Duplicate PINs*.
- **Ranking**: each tag can rank the reviewer higher or lower in Find
  reviewers (*Edit the tags…*); the reason is shown under the name.
- **Duplicate PINs**: *Possible duplicates…* lists two PINs of one site with
  the same ORCID or e-mail, among the Reviewers lists and PIN lookups read.
  *Same person* keeps the first PIN's mark (the second one's tags and note
  join it); their track record, load and acknowledgements then count both.
  *Not the same* stops suggesting the pair. PaperPlaza is not changed.
- **Suggestion**: in the Timeline's Reviewers tab, someone who left 3 or more
  requests unanswered gets *suggest: Non-responsive*. Nothing is set until
  you save the mark.
- **Reviews → Reviewer Marks…** (or Settings → Invitations) lists everyone
  you marked, with a filter by name, tag or note.

### Automatic invitations

In the same window, give an ordered list of reviewers, the number of
reviewers needed and how many to keep invited at once. Whenever someone
declines, or (if you choose) has not answered after a set number of days,
the next name is invited, until enough have accepted. Shinsa never cancels a
request: an unanswered one stays open on PaperPlaza (if that reviewer accepts
later, it counts), is marked *no answer after N days* in the table, and you
cancel it there if you wish. Reviews you requested by hand count toward the
totals. A name that cannot be invited is skipped, with the reason.

The names still waiting show in the table under the paper's current version,
as *Queued (1st)*, *Queued (2nd)*… in list order (*Queued — skipped* with the
reason for a name that could not be invited). Right-click one to invite it
now, remove it from the list or edit the automatic invitations; tick several
(of one paper or several) and click *Invite N queued…* to invite them at once,
with the automatic invitations' options. A name invited this way, or from any
invitation window, counts as invited by the automatic invitations. The filter
*Queued, requested, confirmed or received* shows them with the reviews;
*Queued* shows only them.

Schedules are checked every 30 minutes (Settings → Automation: 15, 30 or
60, at set hours only, or paused) while Shinsa is open (even with its
windows closed), and by `shinsa run-schedules` (e.g. from cron or launchd).
New schedules start from Settings → Invitations.
Each change sends a macOS notification. *Run Automatic Invitations Now…*
(Invitations menu or the menu-bar icon) checks every active schedule, shows
who would be invited, and sends only after you confirm. The
Invitations menu also pauses or resumes all schedules.

### Decisions

*Decisions* (above the table) lists your papers with the reviews of their
current version and the decision due date, those ready for a decision first:
at least as many reviews received as needed (the automatic invitations'
*Reviewers needed*, else Settings → Invitations), or every request answered
with at least one review. Their row also says *Ready for a decision*.

*Prepare the decision…* (that list, the paper's link or right-click) opens
PaperPlaza's decision page of the paper in a Shinsa window:

- The current draft, and every earlier draft with its confidential note (for
  example the senior editor's comments).
- The reviews of this version with their recommendations; *Read them* opens
  the submitted reviews.
- A suggested decision: the middle value of the recommendations (2N, 3N and
  1N give 2N), for the type of paper, among the decisions PaperPlaza offers.
  For a paper without a draft it is preselected and its PaperPlaza letter
  (e.g. *AE Decision Letter 2N*, or the one *for TNs* or *for FPs*) is loaded.
- The decision, the formal report for the authors (when the senior editor's
  page asks for one), the cover message, PaperPlaza's yes/no questions (such as
  a prize) and the confidential note.
- *Load a PaperPlaza letter…* fills the cover message as PaperPlaza's *load*
  does; *Your template…* and *Insert your template…* fill in one of your
  decision templates (*Edit templates…*: placeholders such as
  `%correspondingauthor`, `%recommendations`, `%decision`, `%signature`).

*Save as draft N* saves the draft (overwriting the current one, or as a new
draft); *Save as draft N and notify…* saves it and has PaperPlaza e-mail the
people ticked, as its *Save … and send an e-mail notification* does. Before a
new draft, PaperPlaza's own check runs; its question, if any, is shown to you.
Shinsa reads the page again to check the draft was saved. It never executes the
decision (*Execute the decision and notify the authors* stays on PaperPlaza).
Closing the window with changes not saved asks first.

### Past decisions and messages

Right-click a paper → *Past decisions and messages…* (or right-click the row
of an earlier version or previous submission) to read the paper's *Archive*
on PaperPlaza: for each version, oldest first, the draft decisions with the
confidential notes exchanged with the senior editor, the decision sent to the
authors with its letter and report, and the e-mails and messages sent through
the site (the senior editor's assignment, your messages to reviewers). The
earlier submissions a resubmitted paper comes from are included (opened with
PaperPlaza's *Go to* box, so they need not be in the list). Checkboxes filter by kind; *Open the
letters* unfolds every letter. Shinsa only reads the archive: it never adds,
changes or deletes an archive item.

### Revision check

Right-click a revised or resubmitted paper → *Revision check…* puts what the
authors were asked next to what they sent. On the left: the decision on the
previous version (or on the earlier submission), with the letter to the
authors and your report, from the paper's archive, then each review of that
round in full, with its attachments. On the right: the files of the current
version from the paper's *Files* page, the *Author's response* first, then
the manuscript and any supplementary material, and below them the earlier
versions' files; each opens in its own window, so you can read the response
beside the reviews. Tick *Answered* on a review once you have checked that its
points were dealt with (kept on this computer). Nothing is changed on
PaperPlaza: Shinsa only opens the Files page and its download links.

### Site notes: thanks, confirmation requests, reminders

Settings → Automation sends PaperPlaza's own notes, from its *Reminders and
thanks* pages and with the site's letters, so the site records them as if
you had sent them there. No personal message is sent. Turn them on for each
journal where you are Associate Editor (*Send site notes for my papers in
…*; turning a note on ticks it for the journal you are in, and the settings
warn when notes are on for no journal), then choose:

- **Thank-you notes** for agreeing to review and for submitting a review.
  Only acceptances and reviews dated from the day a note is turned on are
  thanked; the site lists only reviews it has not thanked.
- **Confirmation requests** to reviewers who have not answered an invitation:
  after N days, then every N days, at most M per review.
- **Review reminders** for overdue reviews: N days after the due date, then
  every N days, at most M per review. None is sent before the due date: the
  site's letter is written for late reviews.

Each kind can attach the submission (requests and reminders), send you a
copy, and **ask you first**: the notes then wait in *Send Pending Site
Notes…* (menu-bar icon, Reviews menu, or the button above the table), where
you untick any you do not want. Requests and reminders already recorded on
the site count toward the limits. After sending, Shinsa reads the site's list
again; a note it cannot confirm is shown as such and counts as sent, so it is
never repeated sooner. Everything sent is in Settings → Activity. In viewer
mode the checks only list what would be sent.

**Letters.** By default each note uses PaperPlaza's own letter, in which the
site writes each reviewer's title and name and adds the paper's details below.
For each kind you can choose one of your message templates instead (Settings →
Automation → *Letter*). Its reviewer-name placeholders become the site's. With
placeholders of the paper or the review (such as `%title` or `%deadline`),
Shinsa reads each review first and sends it on its own.

**Sending by hand.** The menu-bar icon and the Reviews menu have *Send
Thank-You Notes for Accepted Reviews…* and *…for Submitted Reviews…*, with
the number of notes on PaperPlaza's list (greyed out when there are none; the
list is read when the papers load, after sending, and at each check interval).
The Reviews menu also has PaperPlaza reminders and confirmation requests.
Right-click reviews for *PaperPlaza reminder…*, *PaperPlaza confirmation
request…* or *PaperPlaza thanks…*; the message window has the same links. Each
opens the site's list with its letter. Tick the reviews, keep PaperPlaza's
letter or pick or edit another, and send. This also works for acceptances and
reviews from before the automatic thanks were turned on. These notes are
recorded like the automatic ones.

**PaperPlaza's letters as templates.** In the message window, the template
menu also lists PaperPlaza's letters of the open journal (thanks, confirmation
request, reminder). They are read from the site once and converted to Shinsa's
placeholders, with the paper's details added at the end.

### Needs you today

*Today* in the header (or Window → *Needs You Today* ⇧⌘T) lists, across
every journal and site, what calls for you, from the open list and the
stored copies of the others (nothing is read anew; each line says how old
its list is):

- **Ready for a decision**: papers under review or waiting for a decision
  whose current version has all its reviews in (at least the number of
  reviewers needed, Settings → Invitations).
- **Overdue reviews**, with how late and the reminders so far.
- **Your own reviews**: invitations to answer, and reviews due within a week
  or overdue.
- **Invitations without an answer** for longer than the days set in Settings
  → Invitations (7 when that option is off).
- **Papers short of reviewers**: fewer agreed than needed, with the
  invitations still waiting and whether automatic invitations are running.

Right-click a line of the open journal for its usual menu (remind, extend,
message…); a line of another journal or site offers to open it in the main
window. With the stored copy turned off, only the open list is used.

### Search stored data

*Search* in the header (or Window → *Search Stored Data* ⇧⌘F) finds words
(all of them) in what Shinsa keeps on this computer: the papers of every
list it stored (number, title, authors, keywords, abstract, the reviewers'
names), your own reviews, your memos, your reviewer marks, what Shinsa sent
by itself and, if you turned it on, the reviews and letters you opened (see
*Reviews and letters kept for searching*). Nothing is sent to the sites. Right-click a result for its
usual menu or to open its journal.

### Reviewer acknowledgements

Reviews → *Reviewer Acknowledgements…* lists the reviewers who sent you a
review in a year (by the day it was received), by site and journal, with how
many and when, from what Shinsa has seen since it was installed. Filter by
journal or name, *Copy the names* (for a journal's thank-you list), or
*Export CSV*. Right-click a name → *Proof of review…* writes a short
certificate (journal, year, how many reviews and when, your signature) to
edit, copy or save as a text file in Downloads; it is sent nowhere.

### Calendar

*Calendar* in the header, Window → Calendar (⇧⌘K) or the menu-bar icon
opens a month view: weeks start on Monday, with week numbers. Each day shows
the review deadlines (open reviews of the current versions; in the reviewer
role, the reviews due from you), the decision deadlines and your own events.
The list beside it details the chosen day; click a deadline to open its
paper. *Save the deadlines as a calendar file…* (below the month) writes
`Shinsa deadlines.ics` to Downloads, with the deadlines of every journal and
role whose list Shinsa has read, for any calendar app; *Keep it up to date*
writes it again whenever a list is read. Each deadline keeps the same
identifier from one file to the next, so a calendar app that uses it updates
the event when you open a newer file rather than adding a copy. Arrow keys move by day and week, Page Up/Down or scrolling by month,
T goes back to today. The boxes at the top choose what is shown.

Your own events come from the Calendar app (every account set up there:
Exchange/Outlook, Google, iCloud…). Shinsa asks macOS for access the first
time you click *Allow access to my calendar…*; it only reads the events, on
this Mac, to show them. Because Shinsa is not signed with an Apple developer
certificate, macOS may ask again after an update. Allow or remove access in
System Settings → Privacy & Security → Calendars. Your events show in
Shinsa.app, not when Shinsa runs from a terminal.

The same small calendar opens wherever you choose a date (the review
deadline of *Invite now*, with +2/+3/+4 weeks buttons), and sits beside the
text of a message to reviewers or to the editors: hover over or click a day
to see what is on it, double-click it (or click *Insert*) to write the date
where the cursor is, in the format chosen above it. Settings → Messages
turns this calendar off.

### Settings

Shinsa → *Settings…* ⌘, (or the menu-bar icon, or *Settings* in the browser).

- **General**: app icon (below); Dock icon; open Shinsa at login in the menu bar (Shinsa.app
  only; it then logs in with the saved password); which notifications to
  show (invitations, site notes, problems, reviews received, overdue, papers
  ready for a decision, your own reviews as a reviewer); new releases (once
  a day Shinsa asks github.com for the latest release, with nothing but its
  name and version, and a line at the top links to a newer one; *Not now*
  hides it until the next release; nothing is downloaded or installed); how
  the table opens.
- **Automation**: pause everything automatic; check every 15, 30 or 60
  minutes; send only between set hours and/or on weekdays (what is held back
  goes at the next allowed check); **away** from one date to another (nothing
  automatic is sent; reminders and confirmations that fall due meanwhile go
  out at the first check after the last day; notifications go on); site
  notes (above).
- **Invitations**: starting values of new automatic invitations; **busy
  reviewers**: automatic invitations pass over someone who already has N
  open reviews with you, or was asked in the last N days (both off at
  first), and take them back once it no longer holds (the schedule's log
  says so). Counted on every site, one person's PINs linked by their ORCID
  or because you said they are the same person. Open requests not seen for
  45 days (their paper left your workspace) no longer count.
- **Messages**: signature and templates; Cc and options new messages start
  with; the calendar beside messages (on or off).
- **Accounts & data**: the sites you use, their logins and saved passwords
  (save, test, forget), automatic connection, viewer mode, the
  simultaneous-logins test, export or import the settings, open the settings
  folder, the stored copy of the sites' lists (below).
- **Activity**: everything Shinsa sent or changed by itself (invitations,
  cancellations, site notes, problems), searchable, exportable to CSV.

### Stored site data

To open faster, Shinsa keeps a copy of what it last read (Settings → Accounts &
data → *Keep a copy of the sites' lists on this computer*, on unless you turn
it off):

- **The last list of each journal and role.** It shows at once when you open
  the role (the counts line says "copy stored at 14:32, reading … again")
  while Shinsa reads the list again, then the fresh list replaces it. Nothing
  can be sent until then: menu items say why, and anything sent is refused.
  If reading fails, the stored copy stays with the error and *Try again*.
- **Reviewers lists** (Find reviewers and invite) and **reviewers looked up by
  PIN**, reused for 7 days. The window says when the list was read; *Read it
  again* reads it anew.
- **Abstracts and keywords.**

Review texts and files are not part of it (but see *Reviews and letters*
below). The copy is in the settings folder
(`site-cache`), not in a settings export. *Forget the stored copy* deletes it,
and so does turning the option off.

### Reviews and letters kept for searching

Settings → Accounts & data → *Keep the reviews and letters I open, to search
them* (off unless you turn it on). From then on, each review you read as an
editor (confidential comments to the editor included), the reviews of papers
you reviewed (*Read the reviews*), and the decisions, letters, drafts and
messages of *Past decisions and messages* are kept, and *Search stored data*
finds words in them; click a result to read it with the words marked.
Attached files are not kept. Only on this computer (`kept-texts.json` in the
settings folder), never in a settings export, never sent anywhere. *Forget
the kept reviews and letters* deletes them, and so does turning the option
off.

### Reading reviews and PDFs

- **As editor**: right-click a reviewer → *Read the review* (the whole form
  from its *Review Details* page, confidential comments included), or a
  paper → *Read the submitted reviews*. Right-click a reviewer → *Past reviews
  by this reviewer* shows their other submitted reviews among the papers in
  the list (this paper's earlier versions first), each with how many words
  it has: a quick way to judge whether a late reviewer is worth waiting for
  (tick *Papers with any status* to include closed papers). Files attached to a review open from
  the review window. Right-click a paper → *Open the manuscript (PDF)* opens
  the current version.
- **As reviewer**: right-click a paper → *Read the reviews* (PaperPlaza's
  *Inspect the reviews*: the other reviewers' recommendations and comments
  to the authors for the versions you reviewed, and the decision), or *Open
  the paper (files)…*.

In the app, PDFs are shown by macOS's own PDF viewer (as in Preview). File →
*Open in Preview*, *Show in Finder* or *Save a Copy to Downloads*. Downloaded
files are kept in `~/Library/Caches/Shinsa` for the session only (emptied at
each start). All of this is allowed in viewer mode.

### Reviewer role

The reviews requested from you in a journal (current ones, or all past
ones), with requester, status, due date and your recommendation. The menu
above the table chooses what is listed: *This journal*, *This site* (every
journal on your Access page, TAC, L-CSS, TCST, …, and its conferences, each
read in turn, with its name on each row; journals where you have no reviewer
workspace are skipped), or *All sites*. Right-click a row for its
details, the paper's files, the other reviews, *History of this paper…*, an
e-mail to the editor, or to copy the paper number. Actions on a row of another
journal open that journal's workspace and come back to yours.

*History of this paper…* lists your requests for every version of the paper
and, for the versions you reviewed, what PaperPlaza's *Inspect the reviews*
shows: the other reviews and the decisions. PaperPlaza shows a version's
reviews and decision only once your own review of it is in, so for a revised
paper you are reviewing again it shows the earlier rounds.

*This site* also reads the conferences where your Access page shows
"Reviewer of submission …" (CDC, ACC, ECC, …). Their requests are answered
and their reviews written as for the journals: right-click → *Accept or
decline…* (to accept, tick the conference's confidentiality agreement; other
requests on the same page stay on "I will decide later"), *Write the
review…* (the conference's own form: Save keeps a draft, Submit sends it),
*Open the paper (files)…*. Once your review is submitted, *Read the reviews*
shows the conference's overview: your review (grade, category, comments to
the author) and the decision, and the other reviews once the conference
shows them (after the decision is sent). *History of this paper* is not
offered for conferences. Once a conference review is accepted, *Delegate reviewer…*
finds a delegate (a doctoral student, a junior colleague) by surname or PIN,
checks the PIN (name and e-mail), saves them as the review's delegate or
removes them. Saving sends nothing: the invitation is sent on PaperCept
(*Delegate* → *Compose and send an invitation email…* → *Send*), as Shinsa has
not seen that step yet. Shinsa never creates PINs. Each such
conference is also in the journal menu, to open its list on its own. A
conference workspace has no "Show all items": Shinsa leaves out its past and
canceled reviews unless *Past reviews too* is ticked, as for the journals. *All sites*
adds the other sites (IFAC, PaperCept): this site's rows show first, and the
other sites are read at the same time in the background, each with its own
login (connected with the others, or with the password saved for it), their
rows joining the table as they come. A line
above the table tells how far each site is. A site already read is not read
again when you change the menu or come back to the list; *Refresh* reads
every site again, and the background check (Settings →
Automation) keeps them current. A site without a saved password is named
above the table and left out. Actions on a row of another site use that
site's login.

**Several sites at once.** The *Site* menu in the header switches between
the connected sites at once: each keeps its login and the list last read
there, so switching back shows it with the time it was read, and the first
visit opens the journal and role you last used there. Automatic invitations
and site notes run for every site, whichever is open in the window: at each
check, each site with active schedules or site notes is handled with its own
login (logged in with its saved password if it is not connected), then put
back as it was. A site whose password is not saved is skipped and noted in
the Activity log. *Run automatic invitations now* and *Send pending site
notes* cover every site too.

Settings → Accounts & data → *Test simultaneous logins* checks once whether
the open site lets two logins of your account work at the same time: both
log in in viewer mode, open their workspaces at once, and must each still see
their own pages; the result and the time saved are shown. (Shinsa itself
uses one login per site.)

**Answering an invitation** (journals): right-click a requested review →
*Accept or decline…* shows the paper (title, authors, abstract, the
manuscript) and the deadline, with an optional cover note; Shinsa answers on
PaperPlaza's own page after you confirm, then checks the workspace shows the
review as confirmed (or declined).

**Writing a review** (journals): right-click a review you accepted → *Write the
review…* opens the journal's own review form, read from PaperPlaza, since each
journal asks its own questions: recommendation, other questions, comments to
the editors and to the authors with their length limits, an attachment. The
required questions are marked. *Save on PaperPlaza* keeps a draft there that
you can change later (Shinsa checks the saved form shows your text); *Submit…*
asks you to confirm, then sends it for good and checks that PaperPlaza lists
the review as submitted. What you type is also kept on this computer until the
review is submitted, so a closed window or an expired session loses nothing.

Notifications (macOS, Settings → General): a new review request, a review of
yours due within three days, and one overdue. Your review deadlines also go
into the calendar file (see Calendar).

### Menu bar, Dock and menus (app)

- **App icon** (Settings → General): the Ensō (default), Seal 審, Stack and
  seal, Close reading, Journal shelf or Referee's pen. It is the Dock icon
  while Shinsa runs, the icon near the clock on Windows (within half a
  minute), and the browser tab's icon. In Finder and Launchpad, and in the
  Dock while Shinsa is not running, the app keeps the Ensō: changing the
  app's own icon would change the signed app, and macOS would ask again for
  the Keychain.
- **Menu-bar icon** (an ensō with a page, at the top right of the
  screen). **Click** it to open Shinsa's window. **Right-click** (or
  Control-click) it for a summary (overdue reviews, unanswered invitations,
  active automatic invitations, site notes and those waiting for approval)
  and the everyday commands: Open Shinsa, Calendar…, Send Pending Site Notes…, Run
  Automatic Invitations Now…, Remind Overdue Reviewers…, Nudge Unanswered
  Invitations…, Reload, Pause All Automation, Settings…, Journal and Role,
  Quit.
- **Closing the main window does not quit**: Shinsa keeps running from the
  menu-bar icon, and automatic invitations keep being checked. Quit with ⌘Q
  or from the icon's menu.
- **Dock icon** (Settings → General): *While a window is open* (default),
  *Always*, or *Never*. macOS shows an app's menus only
  while it has a Dock icon, so with *Never* the menu-bar icon is the way to
  Shinsa's commands.
- **Menus**:
  - Shinsa: Settings… ⌘,.
  - File: Export the Table as CSV ⇧⌘E, Export Settings…, Import Settings…,
    and, for PDF windows, Open in Preview ⇧⌘P, Show in Finder ⇧⌘R, Save a
    Copy to Downloads ⇧⌘S; Close Window ⌘W, Close Other Windows ⌥⌘W (all
    but the main one; a window with unsaved changes asks first).
  - View: status filter, papers with any status (or past reviews), collapse
    or expand all papers, Find ⌘F, Refresh ⌘R, zoom ⌘+ ⌘− ⌘0.
  - Journal: switch journal and role, log out or change site (or use the
    *Site* menu in the header to switch without logging out).
  - Reviews: message ⇧⌘M, extend, cancel or read the selected reviews;
    select the overdue reviews or the unanswered invitations; remind or nudge
    them; send pending site notes; site notes settings; edit the templates;
    reviewer marks; reviewer acknowledgements.
  - Invitations: all schedules, run them now, pause or resume them all,
    pause all automation, open one.
  - Window: Main Window ⌘1, Needs You Today ⇧⌘T, Search Stored Data ⇧⌘F,
    Calendar ⇧⌘K, Timeline ⇧⌘L, Close Other Windows, and every
    open window (also listed in the Dock icon's menu). Close Other Windows is
    in the menu-bar icon's menu too.

While Shinsa waits for the site (sending, reading a long list), a message
with a running time covers the window: nothing else can be clicked, and that
window cannot be closed (nor Shinsa quit) until it is finished.

### Moving to another computer

File → *Export Settings…* saves one file in Downloads with your logins and
PINs for each site, journal and role choices, message templates and
signature, decision templates, automatic invitations, preferences, site
notes (with what was already sent) and your memos on reviews. Passwords are not included: they stay
in the Keychain, and you type each once on the new computer. Keep the file
private.

File → *Import Settings…* on the other computer replaces its settings with
the file's, after copying the current ones to a `backup …` folder in the
settings folder. If Shinsa stays open on both computers, pause all
automation on one of them (Settings → Automation), or both will send.

## Safety

- Every action is shown in full before anything is sent, and a preview can be
  executed only once. The exceptions are what you turn on to run by itself:
  automatic invitations and site notes (which can ask you first, and can be
  paused or limited to set hours).
- Before acting, Shinsa checks that the page it opened belongs to the
  intended paper and review, and refuses otherwise.
- Viewer mode blocks every request that could change something, inside
  Shinsa, before it reaches the site.
- The local server that the windows (or your browser) talk to listens only
  on 127.0.0.1 and requires a random token.
- Reviewer recommendations are computed on your computer; no manuscript data
  is sent to other services.
- Besides the journal sites, Shinsa only asks github.com once a day for the
  latest release (Settings → General can turn it off).

## Where Shinsa keeps its data

| What | Where |
|---|---|
| Logins, PINs, journal and role choices, window positions | `~/Library/Application Support/Shinsa/config.json` |
| Message templates and signature | `~/Library/Application Support/Shinsa/templates.json` |
| Decision templates | `~/Library/Application Support/Shinsa/decision_templates.json` |
| Automatic invitations | `~/Library/Application Support/Shinsa/schedules.json` |
| Your memos on reviews | `~/Library/Application Support/Shinsa/memos.json` |
| Reviewer marks (your tags and notes on reviewers) | `~/Library/Application Support/Shinsa/reviewer-marks.json` |
| Review requests seen (track records) | `~/Library/Application Support/Shinsa/history.json` |
| Papers' Logs read for the timeline | `~/Library/Application Support/Shinsa/paper-logs.json` |
| Stored copy of the sites' lists, Reviewers lists, PIN lookups, abstracts | `~/Library/Application Support/Shinsa/site-cache/` (Settings → Accounts & data) |
| Notifications already shown | `~/Library/Application Support/Shinsa/alerts.json` |
| Reviews and letters kept for searching (if turned on) | `~/Library/Application Support/Shinsa/kept-texts.json` |
| Latest release seen (update check) | `~/Library/Application Support/Shinsa/update-check.json` |
| Deadlines for the calendar file | `~/Library/Application Support/Shinsa/deadlines.json` (the file itself: `~/Downloads/Shinsa deadlines.ics`) |
| Site notes: settings, what was sent, notes waiting for approval | `~/Library/Application Support/Shinsa/notes.json` |
| Activity log (what Shinsa sent by itself) | `~/Library/Application Support/Shinsa/activity.json` |
| Open at login | `~/Library/LaunchAgents/local.shinsa.Shinsa.login.plist` |
| Passwords | macOS Keychain, service "Shinsa", account "all sites" (all of them in one entry) |
| Calendar events | read from the Calendar app when shown; not stored |
| Downloaded PDFs | `~/Library/Caches/Shinsa/files` (emptied at each start) |

## Command line

```
shinsa [--trace DIR] [--no-browser]   Start in your web browser
shinsa app [--background] [--trace DIR]
                                      Start in its own windows (what Shinsa.app does);
                                      --background: in the menu bar only
shinsa list [--trace DIR]             Log in from the terminal and print all reviews (read-only)
shinsa run-schedules [--viewer]       Check the automatic invitations and the site notes
                                      once, with the password saved in the Keychain (for
                                      cron or launchd); follows pause and sending hours
shinsa parse FILE.html...             Show what Shinsa reads from saved PaperPlaza pages
shinsa forget                         Remove the saved passwords from the Keychain
```

`--trace DIR` saves every page received and every form sent to `DIR`, with
the password redacted, for troubleshooting. These files contain confidential
review data: do not share them.

## How it talks to the site

Shinsa behaves like your browser on the same pages. It submits each page's
own form with the button's command name, echoing the hidden `Fields`, `Hash`,
`Token` and `RldCtl` values. It encodes text as windows-1252, as the site
expects, and waits at least 0.4 s between requests. After the site's
60-minute session timeout, or when the session was lost with the internet
connection (any page without the site's Log out link, when an operation
starts), it logs in again automatically and returns to the journal and role
you were in. When the site cannot be reached at all, the message says so; try
again once the connection is back. Links to other
sites and e-mail addresses open in your default browser and mail app.

Every feature is built from pages saved from the site; nothing is guessed.
Features whose pages have not been seen yet are listed below.

## Limitations

Not supported yet, for lack of saved pages:

- PaperPlaza's own cancellation notice after a cancel (Shinsa can send your
  message through *Contact the reviewer* instead);
- PaperPlaza's per-review reminder and thank-you buttons on Review Details
  (Shinsa uses the site's bulk pages instead);
- editing the site's letters for site notes (its default letters are sent);
- editing the invitation letter, or the "Request a rereview" letter (the
  site's default letter is sent);
- the pages shown after *Send* (success is checked on *Manage Reviews*, by
  the message form closing, or, for site notes, on the site's lists read
  again after sending);
- the decision letter behind *More...* on *Inspect the reviews*, and files
  attached to the other reviews shown there;
- the submission menu's *Files* page (other versions and supplementary
  files); the reviewer's file list has only been seen empty;
- reviewer actions (accept, decline, submit a review);
- sending a conference delegate's invitation (done on the site for now);
- a conference's reviews overview after a decision (only seen before one);
- what a conference shows after a review is saved or submitted (checked by
  reading the form or the workspace again), and a conference request declined;
- editor pages on ifac-sms.org and controls.papercept.net (only their Access
  pages and the Automatica reviewer workspace have been seen).

## Development

```
src/main.rs        command line
src/app.rs         macOS windows, menus, menu-bar icon (wry, tao, muda, tray-icon, PDFKit)
src/ui.rs          local web server and its API; serves assets/index.html
src/papercept.rs   the PaperCept site: navigation, parsing, actions
src/http.rs        HTTP client, form submission, viewer-mode guard
src/page.rs        HTML page and form model
src/model.rs       papers, reviews, reviewers
src/scheduler.rs   automatic invitations
src/recommend.rs   reviewer recommendations
src/templates.rs   message templates and placeholders
src/notes.rs       site notes: thanks, confirmation requests, reminders
src/activity.rs    log of what Shinsa sent by itself
src/creds.rs       settings, Keychain, settings export and import
assets/index.html  the whole user interface
scripts/build-app.sh  builds Shinsa.app
```

**Tests**: `cargo test`. Tests never contact the real sites and never touch
your settings or the Keychain. The replay tests run the full flows against
pages saved from the site, served by a local test server. Those pages contain
confidential review data, and so do the names, numbers and texts the tests
expect to read from them; neither is in the repository. To run them with your
own saved pages, put an `expected.json` next to them, in the format of
[`tests/replay-expected.example.json`](tests/replay-expected.example.json)
(all values there are made up), then:

```sh
SHINSA_CAPTURES=/path/to/saved/pages cargo test -- --include-ignored --test-threads=1
```

Never commit saved pages, `expected.json` or `--trace` output.

**Icons**: the six app icons are SVGs in `assets/icon/choices/` (the Ensō,
`enso.svg`, is the app's own icon) and the menu-bar glyph is
`assets/icon/menubar.svg`. `scripts/make-icons.sh` makes every icon file from
them (`Shinsa.icns`, `shinsa.ico`, `menubar.rgba`, and per choice a 512 px
PNG, a 64 px PNG and a 32×32 RGBA image); it needs rsvg-convert, iconutil and
Python with Pillow. The seal's 審 is from Noto Serif JP Bold (SIL Open Font
License), as outlines.

## Support

Shinsa is free and open source. If it is useful to you, you can support its development on
[Ko-fi](https://ko-fi.com/cbriat): also from **Help ▸ Support Shinsa on Ko-fi** in the Mac app, the
icon near the clock on Windows, and Settings → General.

## License and credits

<a href="https://github.com/cbriat"><img src="https://raw.githubusercontent.com/cbriat/cbriat/HEAD/logos/svg/t1e-seal-indigo.svg" width="64" height="64" align="right" alt="CB seal"></a>

Shinsa is released under the [MIT License](LICENSE). Copyright (c) 2026 Corentin Briat.

- The 審 in the *Seal* app icon is a glyph from [Noto Serif JP](https://github.com/google/fonts), under the SIL Open Font License 1.1.
- Shinsa is built on open-source Rust crates (wry, tao, muda, tray-icon, reqwest, keyring and others), each under its own license.
- Shinsa is a personal tool and is not affiliated with PaperCept, PaperPlaza or IFAC.
