Shinsa for Windows (beta)
=========================

Shinsa manages your papers and reviews on PaperPlaza (css.paperplaza.net,
ifac-sms.org, controls.papercept.net). On Windows it runs in your web
browser.

Start
-----
1. Unzip this folder somewhere you keep programs (for example Documents\Shinsa).
   Do not run it from inside the zip.
2. Double-click shinsa.exe.
   The first time, Windows may say "Windows protected your PC": the program is
   not signed yet. Click "More info", then "Run anyway".
3. Shinsa opens in your browser, and its icon (an orange "D") appears near the
   clock. If you don't see it, click the small arrow (^) next to the clock;
   you can drag the icon out of there to keep it visible.

Shinsa keeps running in the background when you close the browser tab:
- click the icon to open Shinsa again in your browser
  (double-clicking shinsa.exe again does the same). If Shinsa is already
  the tab shown in a browser window, that window comes forward instead.
  Otherwise a new tab opens with the list already read (no waiting), and
  the older tab says "Shinsa is open in another tab": you can close it;
- right-click the icon for its menu: the automation status, Open Shinsa,
  Pause All Automation, Quit Shinsa.

To start Shinsa by itself when you log in to Windows: in Shinsa, Settings,
General, tick "Open Shinsa at login". For the automatic invitations and
PaperPlaza notes to run without you logging in each time, also tick
"Log in automatically" in Settings, Accounts & data (it uses the password
saved in Windows Credential Manager).

What is different from the Mac version
--------------------------------------
- Shinsa runs in your browser, not in its own windows.
- Automatic invitations and PaperPlaza notes run while Shinsa runs (icon near
  the clock), and only once you are logged in.
- No notifications yet.
- The calendar shows the review and decision deadlines, not your own events.

Where things are kept
---------------------
- Settings, templates and automatic invitations: %APPDATA%\Shinsa
  (type that in File Explorer's address bar).
- Saved passwords: Windows Credential Manager (Control Panel, Credential
  Manager, Windows Credentials), entries starting with "Shinsa".
- Downloaded PDFs are copied to your Downloads folder when you ask.
Shinsa talks only to the PaperPlaza site you log in to.

Remove Shinsa
-------------
Quit Shinsa (right-click its icon, Quit Shinsa), untick "Open Shinsa at
login" in its settings if you ticked it, then delete this folder and
%APPDATA%\Shinsa, and remove the "Shinsa" entries in Credential Manager.

Problems
--------
This is a beta. If something does not work or looks wrong, note what you did
and what you saw (a screenshot helps) and send it to the person who gave you
Shinsa. Please do not send screenshots that show confidential reviews.
