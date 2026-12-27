Shinsa for Linux (beta)
=======================

Shinsa manages your papers and reviews on PaperPlaza (css.paperplaza.net,
ifac-sms.org, controls.papercept.net). On Linux it runs in your web browser.

Start
-----
    tar xzf Shinsa-<version>-Linux-x64.tar.gz
    ./shinsa/shinsa

Shinsa opens in your default browser. Keep the terminal open while you work:
Ctrl+C (or closing the terminal) quits Shinsa. Run `./shinsa/shinsa --help`
for the other commands.

The program is for 64-bit Intel/AMD PCs (x86-64) with glibc 2.35 or later
(Ubuntu 22.04, Debian 12, Fedora 36 or newer). On other machines, build it
from source (see below).

What is different from the Mac version
--------------------------------------
- Shinsa runs in your browser, not in its own windows; no tray icon.
- Automatic invitations and PaperPlaza notes run only while Shinsa runs.
- "Open at login" and notifications are not available yet.
- The calendar shows the review and decision deadlines, not your own events.

Where things are kept
---------------------
- Settings, templates and automatic invitations: ~/.config/shinsa
- Saved passwords: the system keyring (GNOME Keyring, KWallet), entries
  for the service "Shinsa". Without a keyring, Shinsa logs in but cannot
  save the password, and says so.
- Downloaded PDFs are copied to ~/Downloads when you ask.
Shinsa talks only to the PaperPlaza site you log in to.

Build from source
-----------------
Needs Rust (https://rustup.rs) and a C compiler (build-essential, gcc):
    git clone https://github.com/cbriat/shinsa.git && cd shinsa
    cargo build --release
    ./target/release/shinsa

Remove Shinsa
-------------
Delete the shinsa folder and ~/.config/shinsa, and remove the "Shinsa"
entries from your keyring (for example with Seahorse, "Passwords and Keys").

Problems
--------
This is a beta. If something does not work or looks wrong, note what you did
and what you saw and send it to the person who gave you Shinsa. Please do
not send screenshots that show confidential reviews.
