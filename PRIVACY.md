# Privacy policy

[Türkçe](PRIVACY.tr.md) · applies to KITT System Doctor 0.8.0-beta.1 and later

KITT System Doctor collects no data. There is no telemetry, no account, no
crash report, no update check and no advertising. The developer receives
nothing from your computer.

## What it reads

It reads what your own user may read: `/proc`, `/sys`, the system log, the
state of systemd services, and, where they are installed, UDisks2 and UPower.
This includes program names with their command lines, remote addresses of
connections and events of the system log. It is shown on your screen and kept
in memory until the window closes. Contents of your files, web pages or
messages are not read. Of the crash reporter Apport it reads the log and, from
your own reports in `/var/crash`, only program, process number, signal and time;
the memory, environment and command line in them are not used. Reading leaves no
trace in these files: Apport still offers you a report you have not seen. Serial numbers of USB devices are not read.

## What it stores

These places in your home directory, nothing else:

| Place | Content |
|---|---|
| `~/.config/kitt-system-doctor/` | Settings: theme, language, size, graphics card measurement; the speed of your line if you entered or saved it; another speed test server if you set one |
| `~/.cache/kitt-system-doctor/` | Which icon belongs to which program; column order of the process list |
| `~/.local/state/kitt-system-doctor/setups.json` | Only after you saved a setup or reported a change on the crash analysis page |
| `~/.local/state/kitt-system-doctor/black-box/` | Only after you started the black box: load, temperatures, memory, disks, graphics cards, sleep of devices and error messages of the kernel, the last 30 minutes of each start. At most 50 MB; only your user can read them |
| `~/.local/state/kitt-system-doctor/changes/` | Only after you applied a repair plan: what was changed and the setting before, so that it can be undone. The last 50 plans; only your user can read them |

Measurements and diagnoses are not written to disk, unless you start the
black box or save a report. A report goes to the folder you see beside the button and only your user can
read it. Removing the program leaves
these folders; delete them yourself if you want them gone.

## What it sends

Nothing on its own. These run only when you start them:

| You start | It contacts |
|---|---|
| Detailed diagnosis, `ksd-cli diagnose` | Your router, your name server and one internet address, with a few small packets |
| Delay measurement, `ksd-cli latency` | The router or the address you name |
| Route and name of a connection | The remote address you clicked; your own name server |
| Speed test | The server named in the approval window, `speed.cloudflare.com` unless you set another one. That server sees your internet address, as with any web page. Its operator's privacy policy applies |
| "Open PayPal's page" on the support page | Your browser opens a page of PayPal; the program itself connects to nothing. It passes on neither the amount nor anything about you or the computer, does not learn whether you paid, and keeps no record. PayPal's privacy policy applies there, and PayPal shows the receiver of a payment who sent it |

Opening the window, watching the pages and the automatic check on the start
page send no packet.

## What leaves the computer through you

"Copy report" and the other copy functions put text on the clipboard. Such text
can contain program, service and device names and network addresses. Read it
before you post it anywhere.

The Reports page replaces user and computer names, network addresses, Wi-Fi
names, serial numbers, personal paths, e-mail addresses and sensitive arguments
of commands by placeholders unless you switch that off, and always removes what
looks like a password or an access key. "Copy for AI" only fills the clipboard;
the program contacts no AI service. Rules cannot recognise every personal word,
so look at the preview first.

"Ask AI for a Solution" (AI Repair Bridge) shows a request with the report, the targets and the
actions a plan may use; it leaves the computer only if you copy or save it and
pass it on. What the assistant you choose does with it follows that service's own
rules. The plan that comes back is checked on your computer. A `.ksdresult` file is made anonymous in the same way unless you
switch that off. A mark in these files lets the program recognise a plan for
this computer; nobody else can tell from it which computer it was, or that two
reports come from the same one.

## Administrator rights

The window runs as your user. Counting UDP/QUIC traffic by program is the only
measurement that needs an administrator: the system asks for the password, the
program never sees it, and the counter ends after 10 seconds. It counts bytes,
not contents. A step of a repair plan that changes a service of the system or the
Wi-Fi card asks for the password in the same way, for that one command.

## Changes

A change of this policy is written in the [changelog](CHANGELOG.md).
