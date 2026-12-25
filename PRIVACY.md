# Privacy policy

[Türkçe](PRIVACY.tr.md) · applies to KITT System Doctor 0.6.0-beta.1

KITT System Doctor collects no data. There is no telemetry, no account, no
crash report, no update check and no advertising. The developer receives
nothing from your computer.

## What it reads

It reads what your own user may read: `/proc`, `/sys`, the system log, the
state of systemd services, and, where they are installed, UDisks2 and UPower.
This includes program names with their command lines, remote addresses of
connections and events of the system log. It is shown on your screen and kept
in memory until the window closes. Contents of your files, web pages or
messages are not read. Serial numbers of USB devices are not read.

## What it stores

Two folders in your home directory, nothing else:

| Place | Content |
|---|---|
| `~/.config/kitt-system-doctor/` | Settings: theme, language, size, graphics card measurement; the speed of your line if you entered or saved it; another speed test server if you set one |
| `~/.cache/kitt-system-doctor/` | Which icon belongs to which program; column order of the process list |

Measurements and diagnoses are not written to disk. Removing the program leaves
these two folders; delete them yourself if you want them gone.

## What it sends

Nothing on its own. These run only when you start them:

| You start | It contacts |
|---|---|
| Detailed diagnosis, `ksd-cli diagnose` | Your router, your name server and one internet address, with a few small packets |
| Delay measurement, `ksd-cli latency` | The router or the address you name |
| Route and name of a connection | The remote address you clicked; your own name server |
| Speed test | The server named in the approval window, `speed.cloudflare.com` unless you set another one. That server sees your internet address, as with any web page. Its operator's privacy policy applies |

Opening the window, watching the pages and the automatic check on the start
page send no packet.

## What leaves the computer through you

"Copy report" and the other copy functions put text on the clipboard. Such a
report can contain program, service and device names and network addresses. Read
it before you post it anywhere.

## Administrator rights

The window runs as your user. Counting UDP/QUIC traffic by program is the only
measurement that needs an administrator: the system asks for the password, the
program never sees it, and the counter ends after 10 seconds. It counts bytes,
not contents.

## Changes

A change of this policy is written in the [changelog](CHANGELOG.md).
