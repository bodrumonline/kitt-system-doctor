# Changelog

[Türkçe](CHANGELOG.tr.md)

## 0.9.0-beta.1 (2027-01-02)

Fifth public beta. Settings of 0.8.0-beta.2 are kept.

- Crashes are told apart by what failed: the text of an assertion, a Rust panic, a
  C++ or Qt error, the place in the program or the uppermost functions.
- Fixed: crashes that only the kernel recorded were missing, among them programs
  that stop themselves (`int3`) or run into an invalid instruction.
- A crash of the desktop shows what came before, whether the session ended and
  which services fell with it. These no longer stand as separate errors. A crash
  that ended the session is serious.
- PCI and USB devices have one identity: place, numbers, name and driver. With
  several graphics cards the page tells which gave the picture and which failed.
- Warnings of input devices, USB setup and NVMe disks are explained. Harmless is
  said only if the device worked and nothing speaks against it.
- Every level has its reasons; proven, likely and unverified stand apart on the
  page and in every report. Remedies name their risk and how to undo them.
- Fixed: equal records less than a millisecond apart were taken for copies, so an
  event with 14 records was shown with 4. Events, records and lines of the log are
  counted apart; only real copies are left out, and the card names them.
- Fixed: the speed of a USB controller was broken in the middle of "Gbit/s". Each
  bus has its own line.
- One word for one thing in both languages, e.g. for the degrees of certainty.
- Tested on Ubuntu 26.04 and, for the first time on a real computer, on Kali Linux.
  Intel and NVIDIA graphics are still unconfirmed on real hardware. Read the
  [known limits](docs/en/LIMITATIONS.md).

## 0.8.0-beta.2 (2026-12-31)

Fourth public beta. Settings of 0.8.0-beta.1 are kept.

- About shows the product, its version, developer, license and the Free Forever
  principles. The Slint badge moved from there to the project's start page on
  GitHub, as the Slint license allows.
- Fixed: the refresh rate chosen in Settings was forgotten when the program was
  closed.
- Fixed: the short text of past file system, disk, overheating and USB errors
  ended before the record it announced. It now names the latest one.

## 0.8.0-beta.1 (2026-12-31)

Third public beta. Settings of 0.7.0-beta.1 are kept.

- Hangs of the graphics card follow one model for AMD, Intel, NVIDIA and nouveau:
  events, timeouts, resets of one engine and of the whole card are counted apart,
  for each card, with "worked", "failed" or "without a recorded result". Before,
  a hang and its reset were two incidents. Only AMD was tried on real cards.
- Chain of events: hang, resets and crashed programs in the order of time, each
  tie marked as confirmed, likely or not verified. Closeness in time is never
  called a cause.
- Crashed programs are also read from Apport and `systemd-coredump`. Apport's
  reports are not marked as seen by it. The page says when reports could not be
  read, also when the whole folder `/var/crash` is closed.
- Events of devices that were not recovered are red on the System Errors page and
  in Smart Diagnosis, whose lamp is then no longer green. Serious events come
  before lesser ones, also when they are over.
- The summary of a report counts an event once that both diagnosis and log tell of.
- Fixed: long labels on cards were cut off.

## 0.7.0-beta.1 (2026-12-27)

Second public beta. Settings of 0.6.0-beta.1 are kept.

- Support page at the end of the menu, with a golden heart: 1, 3, 5 or 10 USD.
  Its button opens PayPal's own page in your browser, where you enter the
  amount. Voluntary; no feature depends on it, and it never opens by itself. A
  real payment has not been tried yet.
- Reports page and `ksd-cli report`: nine kinds of report as Markdown, PDF,
  Excel, JSON or plain text, from the present measurements or over 10 seconds to
  5 minutes, with a preview.
- Names, addresses, serial numbers, personal paths and sensitive arguments are
  replaced by placeholders by default. What looks like a password or an access
  key is always removed.
- "Copy for AI" puts a request and the report on the clipboard. Nothing is sent.
- Two reports can be compared: problems gone, remaining and new, and differences
  in use where the measurements are comparable.
- Repair Center: loads a repair plan from a file, by drag and drop or from the
  clipboard, checks it against this computer, shows target, risk, change,
  command and way back of every step, and runs only what you select and approve.
  Measures before and after and can undo changes, also later.
- AI Repair Bridge: "Ask AI for a Solution" on the Reports page puts report,
  targets, catalog of actions and file format into one text for the assistant you
  choose. Nothing is sent; the plan that comes back is checked on this computer.
- Open file formats `.ksdreport`, `.ksdrepair` and `.ksdresult` with JSON
  schemas, and `ksd-cli plan` to check a plan without changing anything.
- Crash Analysis: lists earlier sessions by boot ID, tells orderly from
  unexpected ends, shows the last hour before a crash, the devices involved and
  possible causes with what speaks for and against each, compares all crashes
  with the orderly sessions, and keeps the records after the restart apart. Also
  as a report in every format and with `ksd-cli report --kind crash`.
- Setup: BIOS, microcode, kernel, Mesa, memory speed, PCIe power management,
  graphics firmware and disk counters with source and time. Changes of BIOS and
  kernel are found in the log; others come from a saved setup or your own report
  and are marked as such. Crashes and faults are compared before and after a
  change; a quiet time is not called a solution.
- Black box: an optional recorder that is off by default, needs no administrator
  and works without the window. It keeps the last 30 minutes of load, temperatures,
  memory, disks, graphics cards and device sleep, at most 50 MB in all. After an
  unexpected end the crash analysis and its report show what it measured last. Also
  as `ksd-cli black-box`.
- Repair plans can change whether one PCI device may sleep while running (runtime
  PM): only graphics, USB4, NVMe and the bridges that lead to them, until the
  restart, with approval, and it can be undone.
- Fixed: `ksd-cli report --for-ai` wrote Markdown under any file name, such as
  `.pdf`; it now accepts only Markdown and text.
- Fixed: a service held back by its own processor limit was reported as "The
  processor is fully loaded" while most cores were free.
- Fixed: faults of graphics cards and PCIe devices went unnoticed, and the
  diagnosis then said the kernel log had no hardware errors. Lost completion
  signals (fence), PCIe devices that do not come back from sleep, timeouts of
  the display controller, AER, USB4, NVMe, EDAC, ACPI, hung tasks and kernel
  crashes are now recognised. Single warnings, repeated errors, failed recovery
  and confirmed crashes are told apart, the device is taken from the PCI list of
  that very start, and error records without a rule are counted, not passed over.
- Fixed: on small screens the window opened larger than the screen, and the end of
  the menu was out of reach.
- Fixed: reading the link speed could wake a sleeping PCIe device.
- Fixed: a USB device that hangs held up the list of devices without end.

## 0.6.0-beta.1 (2026-12-25)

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
