# Known limits

[Türkçe](../tr/KISITLAMALAR.md) · [Documents](../README.md) · 0.9.0-beta.1

## Measurement

- **UDP and QUIC by program** are an estimate or a minimum, unless the
  administrator counter runs. The counter matched every byte for 18 processes on
  one real machine; it was not compared with browser traffic.
- **Other users' processes**: their disk and graphics card use, their
  connections by name and their Cron jobs cannot be read without administrator
  rights. The page says how many are missing.
- **Containers and virtual machines** with their own network are not seen from
  outside; their traffic appears as "cannot be told".
- **Other devices** on your network cannot be seen. A full line can be caused by
  one of them.
- **Thermal throttling** can be confirmed only on Intel processors, whose
  counter was never read on a real one. AMD processors do not report it; the
  program shows temperature, limit and clock and says that throttling stays
  unconfirmed.
- **Temperature limit**: known for Intel from the driver and for 15 AMD Ryzen
  desktop models from AMD's product pages. For any other model 90 °C counts as
  high, at a lower certainty.
- **Processes that start and end between two looks** are in no list. Their share
  of the processor is shown as one sum.
- **Escape** does not close the approval dialog; use its *Cancel* button.
- **Very short stutters** are not measured.
- **Stopping a speed test** normally takes effect at once. If the router leaves
  the last ping unanswered, the test ends up to three seconds later.
- **Wi-Fi power saving**: the rule was never confirmed on a real radio.
- **Kernel log**: on some distributions, Debian among them, users outside the
  `adm` or `systemd-journal` group may not read it. Past errors are then
  missing, and the page says so.
- **System errors**: only known kinds of records are explained; other warnings
  of the kernel are listed without a verdict, and the diagnosis and reports say
  how many errors they could not classify. The rules for AMD
  graphics and sleeping PCIe devices come from real logs. Those for NVIDIA and
  Intel graphics, EDAC, AER, USB4 and NVMe were written from the known wording of
  the messages and never tried on a computer with these faults. Whether a USB,
  Wi-Fi or graphics error goes on can be told only from new records.
  [Supported hardware](HARDWARE.md#errors-in-the-log) lists what is real and
  what is imitated.
- **Crashed programs**: the log does not tell when a process began. A crash is
  therefore tied to a hang of the graphics as "likely" at most for now, never as
  confirmed. Apport keeps its log for
  about a week, so older crashes may be missing. Its reports belong to the user
  whose program crashed; those of others are not opened, only counted. Programs
  in containers may be recorded without a name. What a program wrote before it
  crashed is found only if it went to the log. Without a crash reporter and
  without a line of the kernel, a crash shows only as a failed service.
- **Crashes of the desktop**: only GNOME was seen on a real computer. KDE, sway,
  Hyprland, Xorg, Xfce and Cinnamon were tried with invented records. Which card
  gave the picture is known only for the start of the computer. `systemd` and its
  journal are needed.
- **Crash records**: `systemd-coredump` was tried only
  with invented records.
- **Crash analysis** sees only what reached the disk. In a freeze or a power cut
  the last seconds are usually missing, and a crash without any record before it
  stays unexplained. Crash dumps of the kernel (pstore) can be read only with
  administrator rights; the page then says that it could not look.
- **Black box**: the last seconds before a freeze or a power cut can be missing.
  It runs only while you are logged in. Values of NVIDIA cards and the load of Intel
  graphics are not recorded. What lasts less than 5 seconds may not show.
- **Setup**: AGESA can be read only by the administrator and is shown as not
  measured. The memory speed comes from the firmware's own table. The estimate for
  a quiet time assumes that crashes come evenly, which they rarely do.
- **One-time commands**: the log names the command and the process that asked
  for it, not the application. If neither the unit's name nor the path of the
  command tells it, the application stays unknown.
- On many boards case and processor fans are invisible, because no driver for
  the sensor chip is loaded.

## Reports

- **Personal details** are recognised by rules: names and addresses this
  computer knows about itself, and forms such as addresses, paths, serial
  numbers and keys. A name in the free text of another program can stay
  undetected, and so can a password that another program wrote in plain words
  without naming it as one. Read the preview first.
- **A comparison** pairs problems by their kind and by the device or program. If
  a device got another name in between, the problem appears once as gone and once
  as new.
- **Averages** are given for measured periods only. Pressure values and service
  figures are single readings and are marked as such.
- Letters outside Latin, Greek and Cyrillic appear as a box in the PDF; the other
  formats keep them.
- The files were checked with Poppler, Ghostscript and by reading the
  spreadsheet's structure. Microsoft Excel was not tried.

## Repair Center

- **The program checks what a plan would do, not whether it is wise.** An
  assistant can be wrong. Read purpose, change and risk of every step.
- **A plan is bound to its report, not signed.** The program notices a plan for
  another computer or an old report. It cannot tell who wrote it.
- **A solved problem is only seen as such for 10 seconds** before and after. A
  problem that comes and goes can seem solved by chance.
- **Priorities and limits of a service** end when the computer restarts; there
  is no action that makes them permanent.
- **Processor priority** changes the share of a whole application or service and
  works only against others in the same group while the processor is short.
- **Disk priority** needs the scheduler `bfq` or `mq-deadline`. Most NVMe drives
  use none; there the step is refused.
- **Wi-Fi power saving** needs the program `iw` and an administrator. Making the
  connection anew can set it back.
- **Sleep of a PCI device** (`pci.runtime_pm`) counts until the restart and asks for
  the administrator. Keeping a device awake uses more power; how much is not
  measured. A device that cannot wake up may hang the computer at the very moment
  it is told to stay awake. Whether it helps against a fault only time can show.
- The BIOS, the memory speed, firmware, drivers and power management of the whole
  system are never changed; the program only shows them.
- Interrupted work of a stopped or restarted service does not come back.

## Systems

- x86-64 only. ARM was not tried.
- systemd is required for services, jobs and the log. Elsewhere those pages stay
  empty.
- The package was installed only on Ubuntu 26.04, in a virtual machine, and on
  Kali Linux, in a virtual machine and on one real computer (kernel 7.2.15,
  started from a USB stick). See [install](INSTALL.md).
- GNOME (Wayland) and XFCE (X11) were tried. KDE Plasma, Cinnamon, COSMIC and
  others were not.
- [Hardware](HARDWARE.md) that is not AMD is largely unverified.

## The program

- The package is not signed, and there is no package repository, so updates are
  installed by hand.
- No manual page (`man`) and no entry in software centres yet.
- Only changes made by a repair plan can be undone with a click, not those made
  on the pages for processes, services and startup.
- The Repair Center was tried in virtual machines. Wi-Fi power saving was tried
  with a simulated adapter only, and dropping a file with GNOME (Wayland) only.
- Disk priority works only with schedulers that know it (BFQ, and partly
  mq-deadline). Changes to priorities and limits last until the restart.
- Remote routes are traced over IPv4 only.
- **Support page**: PayPal's page takes no amount from outside, so you enter it
  there. The page was opened from the program in virtual machines without
  internet; no payment was made as a test.
- The window opens no larger than the screen. It was used at 1280×720, 1366×768,
  1600×900 and 1920×1080; smaller screens were not tried.
- The memory the process holds grows slowly in long sessions: from 31 to 34 MB
  in 45 minutes of constant use. No leak was found. A run of eight hours has not
  been done.
- Screen readers were not tried.
- Names of units and descriptions come from the system and are not translated.
