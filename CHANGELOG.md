# Changelog

[Türkçe](CHANGELOG.tr.md)

## 0.6.0-beta.1 (not published yet)

First public beta.

### What is in it

- Smart diagnosis with cause, responsible program, evidence, certainty and
  remedies for processor, memory, disk, graphics card, Wi-Fi, name server,
  router, internet line, remote server, USB and background programs.
- Network centre: traffic by program, service and protocol, connections, delay,
  name servers, route, optional speed test, optional exact count of UDP and QUIC.
- Pages for processor, memory, graphics cards, disks with health, battery,
  sensors, USB, processes, services, startup applications, automatic jobs and
  system errors.
- Every change is shown with its effects and its exact command and waits for
  approval.
- System errors as incidents: related records grouped by device, service,
  program and time; ongoing, repeating and past ones apart; codes explained with
  causes and remedies; one-time commands kept out of the way; raw records one
  click away.
- `ksd-cli`, with English and Turkish command names, `--version` and `--help`.
- English and Turkish, light and dark.
- Debian package.

### Fixed since the last test build

- An installation disc or stick is always full and was reported as "nearly
  full". It no longer counts as a disk to write to.
- When the user may not read the system log, the diagnosis said "read failed".
  It now says "not permitted".
- The disk of a virtual machine was called a spinning disk, and its missing
  health data was blamed on UDisks2. Both are now stated as "not reported".

- A processor close to its temperature limit went without a warning when the
  limit was not exactly 95 °C or the load ended before the sensor was read. The
  limit now comes from the driver or from AMD's product page for the model, and
  a high temperature is kept apart from confirmed throttling.
- Work of processes that end within seconds, such as compilers in a build, was
  missing from the share of the responsible service and unexplained in the
  process list.
- A task in a scope of its own now names the application that started it.
- A finding about a load that is over could stay on the start page for ten
  minutes. It is now marked as an earlier measurement and measured again.
- After the clock was set back, the system log looked empty and the program said
  "not permitted". It now reads the log in that case too.

### Please note

- Tested on one AMD machine and in two virtual machines. Read
  [Hardware](docs/en/HARDWARE.md) and [Known limits](docs/en/LIMITATIONS.md).
- The package is not signed.
- Forked from [rproc](https://github.com/Trystan-SA/rproc) by Trystan Sarrade.
