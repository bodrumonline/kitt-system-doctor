# Frequently asked questions

[Türkçe](../tr/SSS.md) · [Documents](../README.md)

**How is this different from a task manager?**
A task manager shows numbers. This program also compares them and says which one
explains the slowness, who causes it and how certain that is. If nothing
explains it, it says that too.

**Is it really free? What is the catch?**
Every feature is free and stays free. No advertising, subscription, account or
telemetry. Anyone who wants to can support the work under **Support Us**; nothing
depends on it. See the [release policy](../YAYIN-POLITIKASI.md).

**How does support work, and why do I type the amount myself?**
**Support Us** opens PayPal's own page in your browser. That page has one empty
amount field and takes no amount from outside, so the program reminds you what
you chose and you enter it there; PayPal shows the total before you approve. The
program asks for no payment details, does not learn whether you paid and never
opens the page by itself. Payments are not tax-deductible donations.

**Does it use artificial intelligence or a cloud service?**
No. The diagnosis is a set of fixed rules that run on your computer. The same
measurements give the same answer. **Copy for AI** on the Reports page only puts
a report on the clipboard, for you to paste where you like.

**What is the AI Repair Bridge? Can an assistant repair my computer with it?**
An assistant can write a plan; only you can carry it out. **Ask AI for a
Solution** on the Reports page makes one text with the report, the targets and
the allowed actions. You give it to the assistant of your choice and bring the
answer back to the Repair Center. The plan may use a fixed list of actions and no
commands of its own. The program checks every step on your computer and runs only
what you select and approve. Any assistant will do, as the
[file formats](FILE-FORMATS.md) are open. An assistant can be wrong: the check
shows what a step would do, not whether it is wise.

**My computer froze or restarted by itself. Can it tell why?**
Often it can tell what happened before: **Crash Analysis** shows the last hour of
the session, the devices involved and what speaks for and against each possible
cause. A freeze or a power cut can leave no record at all, and then the cause
stays open. The black box, which you can switch on there, keeps the last
measurements for the next time.

**Does it need the internet?**
No. Only the delay, route and speed measurements use the network, and only when
you start them. See the [privacy policy](../../PRIVACY.md).

**Does it slow the computer down itself?**
On the test machine (8 cores, Ryzen 7) the start page used about 0.4 % of one
core and 15–40 MB of memory. The process list, its heaviest page, used about
1.7 % of one core. After closing the window nothing runs, except the black box if
you switched it on.

**Why does it ask for my password?**
It does not. The system does, in two cases: you approved a change that needs an
administrator, such as one to a system service, or you started the UDP/QUIC
counter. The program never sees the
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
