# KITT System Doctor

[Türkçe](README.tr.md)

**Find the problem. Understand the cause. Apply a safe fix. Verify the result.**

Why is this computer slow, and why did it crash? KITT System Doctor measures a
Linux machine and answers with the cause, the program or device responsible, the
evidence and how certain it is. What could not be measured is said, never shown
as zero.

It is **free forever**: every feature, no advertising, no subscription, no
account, no telemetry. See the [release policy](docs/YAYIN-POLITIKASI.md).

![A backup fills the upload line: the start page names the service, its timer, the measured delay and the remedy](img/overview-en.png)

> **Public beta, version 0.9.0-beta.1.** Developed and tested on one AMD
> machine, with Ubuntu and Kali Linux, and in virtual machines. Please read the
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
  explained, causes, remedies and whether they still go on. Faults of graphics
  cards and PCIe devices are tied to the device they came from.
- **Crash analysis.** How earlier sessions ended, what happened in the hour before
  a crash, on which device, what the crashes have in common, and whether they
  became fewer after a change of BIOS, kernel or setup.
- **Black Box Recorder.** Optional and off by default. Keeps the last 30 minutes of
  load, temperatures, memory, disks and graphics cards, so that a crash leaves a
  trace.
- **Reports.** Markdown, PDF, Excel, JSON or text, made on your computer, with
  personal details replaced and a preview first. Two of them can be compared.
- **AI Repair Bridge.** Puts the report, the possible targets and the allowed
  actions into one text for the AI assistant you choose. The program contains no
  AI and contacts none: you pass the text on, and the plan that comes back is
  checked on your computer, step by step.
- **Repair Center.** Loads such a plan, or one a person wrote, from an open file
  format. Shows target, risk, exact command and way back of every step, runs only
  what you select and approve, measures before and after, and undoes what can be
  undone.
- **Command line.** `ksd-cli` prints the same measurements and the diagnosis.

Turkish and English.

## What it does not do

- No service stays behind; nothing runs once the window is closed. The one
  exception is the black box for crashes, and only while you keep it switched on.
- Nothing is sent anywhere. Delay, route and speed tests run only when you
  start them, and the support page opens PayPal only when you press its button.
- Nothing is changed on its own. Every action first shows its effects and the
  exact command and waits for approval.
- The window never runs as administrator.

## Install on Debian, Ubuntu, Linux Mint, Pop!_OS

Download [the package](https://github.com/bodrumonline/kitt-system-doctor/releases/download/v0.9.0-beta.1/kitt-system-doctor_0.9.0-beta.1_amd64.deb)
and [its SHA-256 sum](https://github.com/bodrumonline/kitt-system-doctor/releases/download/v0.9.0-beta.1/kitt-system-doctor_0.9.0-beta.1_amd64.deb.sha256)
into the same folder, then:

```sh
sha256sum -c kitt-system-doctor_0.9.0-beta.1_amd64.deb.sha256
sudo apt install ./kitt-system-doctor_0.9.0-beta.1_amd64.deb
```

Remove it with `sudo apt remove kitt-system-doctor`. It was installed, used
and removed on Ubuntu 26.04 and Kali Linux; which other systems should work, and
what to do if something fails, is in [Install and remove](docs/en/INSTALL.md).

## Pictures

Taken in a virtual machine. The situations were prepared, the measurements are
real. Only the event of the graphics card in the last picture is an invented
example: a virtual machine has no such card.

| | |
|---|---|
| ![Evidence, certainty and what stays unknown](img/diagnosis-en.png) | ![An unexpected end and the last measurements of the black box](img/crash-en.png) |
| ![Errors of the log grouped into incidents](img/errors-en.png) | ![Which program talks to whom, and what limits it](img/connections-en.png) |
| ![A report with its preview; personal data is made anonymous](img/reports-en.png) | ![AI Repair Bridge: the request you give to the assistant of your choice](img/bridge-en.png) |
| ![A repair plan, checked on this computer: target, risk, change and command of each step](img/repair-en.png) | ![Every change shows its effects and the exact command first](img/approval-en.png) |
| ![The black box: what it keeps and what it leaves out](img/black-box-en.png) | ![Chain of events of a graphics card that did not answer: timeout, resets and the program that crashed, with the certainty of each tie](img/chain-en.png) |

## Command line

```sh
ksd-cli diagnose    # why is it slow, about 12 seconds
ksd-cli summary     # state of the system
ksd-cli network 3   # TCP use by service, process and connection
ksd-cli latency     # answer time of the router
ksd-cli report --file report.pdf   # a report; the ending chooses the format
ksd-cli plan solution.ksdrepair    # check a repair plan; changes nothing
```

## Documents

| | |
|---|---|
| [User guide](docs/en/USER-GUIDE.md) | reading a finding, every page, actions |
| [Install and remove](docs/en/INSTALL.md) | also: build from source |
| [File formats](docs/en/FILE-FORMATS.md) | `.ksdreport`, `.ksdrepair`, `.ksdresult` |
| [Questions](docs/en/FAQ.md) | |
| [Hardware](docs/en/HARDWARE.md) | what was tested on real devices and what was not |
| [Known limits](docs/en/LIMITATIONS.md) | |
| [Changelog](CHANGELOG.md) | |
| [Technologies and third-party licenses](#technologies-and-third-party-licenses) | at the end of this page |
| [Privacy](PRIVACY.md) · [Security](SECURITY.md) · [Contributing](CONTRIBUTING.md) | |

## Optional programs

| Program | Adds |
|---|---|
| `udisks2` | disk health |
| `upower` | batteries of wireless devices |
| `curl` | speed test |
| `bpftrace` and `pkexec` | UDP/QUIC traffic by program; asks for the administrator's password, ends after 10 seconds |

## Artificial intelligence

This program was developed with substantial help from AI coding assistants. The
program itself runs no AI model and needs no connection to one: its diagnosis is
a set of fixed rules that run on your computer. AI Repair Bridge is optional; you
decide whether to give its text file to an assistant, and the program sends
nothing itself.

## Limits

- The kernel does not count UDP/QUIC bytes per process. Without the counter
  above such values are an estimate or a minimum, and marked as such.
- Developed and tested on one AMD machine. NVIDIA and Intel cards, laptop
  batteries and SATA disks were tested with imitated system files only or not at
  all. Crashes of KDE, Sway, Hyprland and X11 were tried with made-up records.
  The [hardware list](docs/en/HARDWARE.md) keeps this apart.
- What belongs to other users (disk and graphics use of their processes, their
  Cron jobs) cannot be read without administrator rights.
- Containers in their own network namespace are not visible.
- Flatpak and Snap would hide the other processes from it and are not offered.

## Support

If you want to, support the work with 1, 3, 5 or 10 USD: **Support Us**, the
golden heart at the end of the menu, opens
[PayPal's page](https://www.paypal.com/ncp/payment/625ELFAHCRSPA) in your
browser. You enter the amount there. Support is voluntary and buys nothing:
every feature stays free, and nothing is locked, delayed or nagged about for
those who do not give. The project is not a charity and payments are not
tax-deductible donations. The page opens, but a real payment has not been tried
yet; if something goes wrong there, please open an issue.

![The support page: 1, 3, 5 or 10 USD, and what stays free](img/support-en.png)

## License

Developed by Gökhan Arslan under the KITT brand. MIT, see [LICENSE](LICENSE). Forked from
[rproc](https://github.com/Trystan-SA/rproc) by Trystan Sarrade at commit
`9d53a25b`; its history is part of this repository, see [NOTICE.md](NOTICE.md).

## Technologies and third-party licenses

KITT System Doctor is written in Rust. Its window is made with Slint 1.16.1, used
under the [Slint Royalty-free License 2.0](https://github.com/slint-ui/slint/blob/v1.16.1/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md).
All components with their licenses and copyright notices:
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

<a href="https://slint.dev"><img src="img/MadeWithSlint-logo-whitebg.png" alt="Made with Slint" width="212"></a>
