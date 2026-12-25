# KITT System Doctor

[Türkçe](README.tr.md)

Why is this computer slow? KITT System Doctor measures a Linux machine and
answers with the cause, the program responsible, the evidence and how certain
it is. What could not be measured is said, never shown as zero.

It is **free forever**: every feature, no advertising, no subscription, no
account, no telemetry. See the [release policy](docs/YAYIN-POLITIKASI.md).

> Not released yet. Version 0.1.0 is a test build.

## What it does

- **Smart diagnosis.** Names bottlenecks of processor, memory, disk, graphics
  card, Wi-Fi, DNS, router, internet line and remote server, and tells what is
  going on now from what the system log recorded earlier.
- **Network centre.** Traffic by program, service and protocol, remote
  addresses, delay, loss, route, Wi-Fi, VPN, and a speed test on request.
- **Hardware pages.** Processor, memory, every graphics card, every disk with
  its health, sensors, fans, batteries, USB and peripherals.
- **Software pages.** Processes, services, startup applications, automatic jobs
  and system errors.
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

There is no download yet. Build the package yourself:

```sh
packaging/deb/build.sh
sudo apt install ./target/deb/kitt-system-doctor_0.1.0_amd64.deb
```

It needs glibc 2.34 or newer (Debian 12, Ubuntu 22.04). Remove it with
`sudo apt remove kitt-system-doctor`. For other distributions see the
[distribution report](docs/DAGITIM-RAPORU.md) (Turkish).

## Build from source

Needs a Rust toolchain with edition 2024 and, by their Debian names,
`libfontconfig1-dev`, `libxkbcommon-dev`, `libx11-dev`, `libxcb1-dev`,
`libwayland-dev`.

```sh
cargo build --release --locked
target/release/ksd              # window
target/release/ksd-cli teshis   # diagnosis, about 11 seconds
target/release/ksd-cli ozet     # system summary
target/release/ksd-cli ag 3     # TCP use by service, process, connection
target/release/ksd-cli gecikme  # round-trip time to the router
```

`packaging/kullanici/kur.sh` adds a build from this folder to the applications
menu of the current user, `kur.sh kaldir` removes it.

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
  batteries, SATA disks and virtual machines were tested with imitated system
  files only. The [compatibility list](docs/DONANIM-UYUMLULUGU.md) (Turkish)
  keeps real and imitated tests apart.
- What belongs to other users (disk and graphics use of their processes, their
  Cron jobs) cannot be read without administrator rights.
- Containers in their own network namespace are not visible.
- Flatpak and Snap would hide the other processes from it and are not offered.

## Donations

Anyone who wants to may donate 1 USD or more. Nothing is locked, delayed or
nagged about for those who do not. There is no donation link yet.

## License

MIT, see [LICENSE](LICENSE). Forked from
[rproc](https://github.com/Trystan-SA/rproc) by Trystan Sarrade at commit
`9d53a25b`; its history is part of this repository, see [NOTICE.md](NOTICE.md).
The window uses [Slint](https://slint.dev) under its Royalty-free License 2.0.
All components with their notices:
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
