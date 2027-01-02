# Supported hardware

[Türkçe](../tr/DONANIM.md) · [Documents](../README.md)

Three levels of evidence are kept apart:

- **Real:** tested on the test machine with the real device.
- **Imitated:** tested with invented system files or recorded text of other
  machines. This shows that the program reads such files correctly. It does
  **not** show that the real driver writes them that way.
- **Not verified:** there is code, but no end-to-end test of any kind.

Test machine: AMD desktop processor, separate and built-in AMD graphics, two
NVMe disks, Wi-Fi, USB devices. It has no battery, SATA disk, spinning disk,
NVIDIA or Intel card. It ran Ubuntu 26.04 and, for 0.9.0-beta.1, also Kali Linux
(XFCE on X11, kernel 7.2.15): graphics card, NVMe disks, PCI and USB devices and
temperatures agreed with what the kernel reports.

## Graphics cards

| Case | Evidence |
|---|---|
| AMD separate card (`amdgpu`): load, VRAM, temperature, power, fan, clocks, link | Real |
| AMD built-in | Real |
| Two cards together | Real (AMD + AMD); imitated (Intel + NVIDIA) |
| Not waking a sleeping card | Real; on the test machine the separate card never sleeps |
| Load and memory of the card by process | Real, only for your own processes |
| Intel built-in (`i915`): clock, load summed from processes | Imitated |
| Intel separate (`xe`): clock, temperature, power | Imitated; load by process **not verified** |
| NVIDIA, proprietary driver | **Not verified** |
| NVIDIA, `nouveau` | Imitated; it reports no load, and the page says so |
| Card without a driver | Imitated; shows name and vendor and a warning, invents no value |
| External card (Thunderbolt, USB4) | Imitated; with a real box **not verified** |
| Card of a virtual machine, virtio | Real virtual machine; shown as a virtual card that reports no load |
| Other virtual cards (QXL, VMware…) | Imitated |

## Disks

| Case | Evidence |
|---|---|
| NVMe: speed, latency, queue, temperature | Real |
| NVMe health | Real, through UDisks2, without administrator rights |
| SATA SSD and spinning disk: kind, speed | Imitated |
| SATA SMART | Recorded answer; with a real disk **not verified** |
| Not disturbing the sleep of a spinning disk | It is never asked for its temperature; with a real disk **not verified** |
| USB stick, empty card reader | Imitated |
| Network and cloud drives | Left alone on purpose |

## Battery

| Case | Evidence |
|---|---|
| Laptop battery: charge, power, health, cycles, time left | Imitated |
| Two batteries | Imitated |
| Battery that reports little | Imitated; every missing value is marked as not reported |
| Battery of a wireless mouse or keyboard | **Not verified** |

## Sensors and virtual machines

- Processor temperature: AMD (`k10temp`) real; Intel (`coretemp`) **not
  verified**.
- Warning near the temperature limit: real on a Ryzen 7 9800X3D at 92–94 °C;
  other models imitated. Throttling counter of Intel: imitated.
- Without a sensor the line stays empty and says why; `0 °C` is never shown.
- Virtual machines: all 18 pages were opened in two complete desktops under
  QEMU/KVM (Ubuntu 26.04 with GNOME on Wayland, Kali 2026.4 with XFCE on X11).
  VirtualBox and VMware were **not tried**.

## Errors in the log

What the program can recognise in the kernel log and in crash records. An
imitated case was written from the source code or the known wording of the
driver. It shows that such a record is read correctly, **not** that a real card
writes it that way.

| Case | Evidence |
|---|---|
| AMD (`amdgpu`): timeout, engine reset, full reset, affected program | Real, on a separate and a built-in card |
| AMD: failed full reset, two cards hanging at once | Imitated |
| Intel (`i915`, `xe`): hang, reset, failed reset | Imitated; on a real card **not verified** |
| NVIDIA, proprietary driver: Xid messages, card lost | Imitated; on a real card **not verified** |
| NVIDIA, `nouveau`: hang, stopped program | Imitated; on a real card **not verified** |
| USB keyboard that describes itself wrongly (HID) | Real, one keyboard; other devices imitated |
| USB device that does not answer during setup | Real, one device; other devices imitated |
| NVMe disk that describes itself incompletely | Real, two disks; other makers imitated |
| Several cards: which gives the picture, which has the error | Real (AMD + AMD); Intel + NVIDIA imitated |
| Crash of the desktop that ends the session | Real with GNOME on Wayland; KDE, sway and Xorg imitated |
| Crash of the desktop while the session goes on | Imitated (KDE, Xfce, Cinnamon, Hyprland, Xwayland) |
| Programs that stop themselves (`int3`, invalid instruction) | Real with Chrome; Electron imitated |
| Crashed programs from Apport | Real (Ubuntu 26.04) |
| Crashed programs from `systemd-coredump` | Imitated; on a real system **not verified** |

## Help wanted

Reports from these machines are worth the most:

1. NVIDIA with the proprietary driver (load, VRAM, sleep);
2. a laptop with two graphics cards (battery, sleeping card, closing the lid);
3. SATA SSD and spinning disk (SMART, sleep);
4. Intel Arc or recent built-in Intel graphics;
5. a desktop inside VirtualBox or VMware;
6. a hang of an Intel or NVIDIA card, or a crash recorded by `systemd-coredump`:
   the anonymous report of the System Errors page is enough.

How to report: [Contributing](../../CONTRIBUTING.md).
