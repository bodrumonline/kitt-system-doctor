# KITT System Doctor

[Türkçe](README.tr.md)

Why is this computer slow? KITT System Doctor measures a Linux machine and
answers with the cause, the program responsible, the evidence and how certain
it is. What could not be measured is said, never shown as zero.

It is **free forever**: every feature, no advertising, no subscription, no
account, no telemetry. See the [release policy](docs/YAYIN-POLITIKASI.md).

![A backup fills the upload line: the start page names the service, its timer, the measured delay and the remedy](img/overview-en.png)

> **First public beta, version 0.6.0-beta.1.** Developed and tested on one AMD
> machine and in two virtual machines. Please read the
> [known limits](docs/en/LIMITATIONS.md).

## What it does

- **Smart diagnosis.** Names bottlenecks of processor, memory, disk, graphics
  card, Wi-Fi, DNS, router, internet line and remote server, and tells what is
  going on now from what the system log recorded earlier.
- **Network centre.** Traffic by program, service and protocol, remote
  addresses, delay, loss, route, Wi-Fi, VPN, and a speed test on request.
- **Hardware pages.** Processor, memory, every graphics card, every disk with
  its health, sensors, fans, batteries, USB and peripherals.
- **Software pages.** Processes, services, startup applications and automatic
  jobs.
- **System errors.** Records of the log grouped into incidents, with their codes
  explained, causes, remedies and whether they still go on.
- **Command line.** `ksd-cli` prints the same measurements and the diagnosis.

Turkish and English.

## What it does not do

- No service stays behind; nothing runs once the window is closed.
- Nothing is sent anywhere. Delay, route and speed tests run only when you
  start them.
- Nothing is changed on its own. Every action first shows its effects and the
  exact command and waits for approval.
- The window never runs as administrator.

## Install on Debian, Ubuntu, Linux Mint, Pop!_OS

Download [the package](https://github.com/bodrumonline/kitt-system-doctor/releases/download/v0.6.0-beta.1/kitt-system-doctor_0.6.0-beta.1_amd64.deb)
and [its SHA-256 sum](https://github.com/bodrumonline/kitt-system-doctor/releases/download/v0.6.0-beta.1/kitt-system-doctor_0.6.0-beta.1_amd64.deb.sha256)
into the same folder, then:

```sh
sha256sum -c kitt-system-doctor_0.6.0-beta.1_amd64.deb.sha256
sudo apt install ./kitt-system-doctor_0.6.0-beta.1_amd64.deb
```

Remove it with `sudo apt remove kitt-system-doctor`. It was installed and used
on Ubuntu 26.04 and Kali 2026.4; which other systems should work, and what to do
if something fails, is in [Install and remove](docs/en/INSTALL.md).

## Pictures

Taken in a virtual machine. The situations were prepared, the measurements are
real.

| | |
|---|---|
| ![Evidence, certainty and what stays unknown](img/diagnosis-en.png) | ![Errors of the log grouped into incidents](img/errors-en.png) |
| ![Which program talks to whom, and what limits it](img/connections-en.png) | ![Every change shows its effects and the exact command first](img/approval-en.png) |

## Command line

```sh
ksd-cli diagnose    # why is it slow, about 12 seconds
ksd-cli summary     # state of the system
ksd-cli network 3   # TCP use by service, process and connection
ksd-cli latency     # answer time of the router
```

## Documents

| | |
|---|---|
| [User guide](docs/en/USER-GUIDE.md) | reading a finding, every page, actions |
| [Install and remove](docs/en/INSTALL.md) | also: build from source |
| [Questions](docs/en/FAQ.md) | |
| [Hardware](docs/en/HARDWARE.md) | what was tested on real devices and what was not |
| [Known limits](docs/en/LIMITATIONS.md) | |
| [Changelog](CHANGELOG.md) | |
| [Privacy](PRIVACY.md) · [Security](SECURITY.md) · [Contributing](CONTRIBUTING.md) | |

## Optional programs

| Program | Adds |
|---|---|
| `udisks2` | disk health |
| `upower` | batteries of wireless devices |
| `curl` | speed test |
| `bpftrace` and `pkexec` | UDP/QUIC traffic by program; asks for the administrator's password, ends after 10 seconds |

## Limits

- The kernel does not count UDP/QUIC bytes per process. Without the counter
  above such values are an estimate or a minimum, and marked as such.
- Developed and tested on one AMD machine. NVIDIA and Intel cards, laptop
  batteries and SATA disks were tested with imitated system files only or not at
  all. The [hardware list](docs/en/HARDWARE.md) keeps this apart.
- What belongs to other users (disk and graphics use of their processes, their
  Cron jobs) cannot be read without administrator rights.
- Containers in their own network namespace are not visible.
- Flatpak and Snap would hide the other processes from it and are not offered.

## Donations

Anyone who wants to may donate 1 USD or more. Nothing is locked, delayed or
nagged about for those who do not. There is no donation link yet.

## License

Developed by Gökhan Arslan under the KITT brand. MIT, see [LICENSE](LICENSE). Forked from
[rproc](https://github.com/Trystan-SA/rproc) by Trystan Sarrade at commit
`9d53a25b`; its history is part of this repository, see [NOTICE.md](NOTICE.md).
The window uses [Slint](https://slint.dev) under its Royalty-free License 2.0.
All components with their notices:
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
