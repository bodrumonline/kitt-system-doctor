# Known limits

[Türkçe](../tr/KISITLAMALAR.md) · [Documents](../README.md) · 0.6.0-beta.1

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
- **Wi-Fi power saving**: the rule was never confirmed on a real radio.
- **Kernel log**: on some distributions, Debian among them, users outside the
  `adm` or `systemd-journal` group may not read it. Past errors are then
  missing, and the page says so.
- **System errors**: only known kinds of records are explained; other warnings
  of the kernel are listed as unimportant, without a verdict. Whether a USB,
  Wi-Fi or graphics error goes on can be told only from new records.
- **One-time commands**: the log names the command and the process that asked
  for it, not the application. If neither the unit's name nor the path of the
  command tells it, the application stays unknown.
- On many boards case and processor fans are invisible, because no driver for
  the sensor chip is loaded.

## Systems

- x86-64 only. ARM was not tried.
- systemd is required for services, jobs and the log. Elsewhere those pages stay
  empty.
- The package was installed only on Ubuntu 26.04 and Kali 2026.4, both in
  virtual machines. See [install](INSTALL.md).
- GNOME (Wayland) and XFCE (X11) were tried. KDE Plasma, Cinnamon, COSMIC and
  others were not.
- [Hardware](HARDWARE.md) that is not AMD is largely unverified.

## The program

- The package is not signed, and there is no package repository, so updates are
  installed by hand.
- No manual page (`man`) and no entry in software centres yet.
- A change cannot be undone with one click.
- Remote routes are traced over IPv4 only.
- The memory the process holds grows slowly in long sessions: from 31 to 34 MB
  in 45 minutes of constant use. No leak was found. A run of eight hours has not
  been done.
- Screen readers were not tried.
- Names of units and descriptions come from the system and are not translated.
