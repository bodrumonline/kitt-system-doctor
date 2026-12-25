# Frequently asked questions

[Türkçe](../tr/SSS.md) · [Documents](../README.md)

**How is this different from a task manager?**
A task manager shows numbers. This program also compares them and says which one
explains the slowness, who causes it and how certain that is. If nothing
explains it, it says that too.

**Is it really free? What is the catch?**
Every feature is free and stays free. No advertising, subscription, account or
telemetry. Later there may be a way to donate 1 USD or more; nothing depends on
it. See the [release policy](../YAYIN-POLITIKASI.md).

**Does it use artificial intelligence or a cloud service?**
No. The diagnosis is a set of fixed rules that run on your computer. The same
measurements give the same answer.

**Does it need the internet?**
No. Only the delay, route and speed measurements use the network, and only when
you start them. See the [privacy policy](../../PRIVACY.md).

**Does it slow the computer down itself?**
On the test machine (8 cores, Ryzen 7) the start page used about 0.4 % of one
core and 15–40 MB of memory. The process list, its heaviest page, used about
1.7 % of one core. After closing the window nothing runs.

**Why does it ask for my password?**
It does not. The system does, in two cases: you approved a change to a system
service, or you started the UDP/QUIC counter. The program never sees the
password and never runs as administrator itself.

**It says "estimate" or "≥" for network traffic. Why?**
The kernel counts TCP bytes by connection, but not UDP and QUIC bytes by program.
Video and browser traffic often use QUIC. The administrator counter measures them
for ten seconds.

**A value says "not reported by the system". Is my hardware broken?**
No. The driver or the device offers no such value. The program says so instead
of showing a zero.

**It found nothing, but the computer is slow.**
Run the detailed diagnosis while it is slow and choose what you noticed under
Options. Very short stutters are not measured yet; see
[known limits](LIMITATIONS.md).

**Which hardware works?**
AMD processors and graphics cards and NVMe disks were tested on a real machine.
NVIDIA, Intel, SATA and laptop batteries were not. See
[hardware](HARDWARE.md); reports are welcome.

**Will there be a Flatpak, Snap or AppImage?**
Not Flatpak or Snap: their isolation hides the other processes, so the question
"why is it slow" could not be answered. RPM and Arch packages are next.

**Is there a version for Windows or macOS?**
No. It reads interfaces of the Linux kernel and systemd.

**Can I use it on a server?**
`ksd-cli` works without a desktop, for example over SSH.

**What does it have to do with rproc?**
It started as a fork of [rproc](https://github.com/Trystan-SA/rproc) by Trystan
Sarrade (MIT) and keeps its history and copyright notice. It is a separate
project and not endorsed by rproc. See [NOTICE](../../NOTICE.md).
