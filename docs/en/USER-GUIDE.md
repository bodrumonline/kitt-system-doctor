# User guide

[Türkçe](../tr/KULLANIM.md) · [Documents](../README.md)

## The computer is slow: what now?

1. Open **KITT System Doctor** while it is slow.
2. Read the line at the top of the start page. It says whether something is
   wrong at this moment.
3. Click **Smart Diagnosis**, then **Detailed diagnosis**. It takes about
   12 seconds. Under **Options** you can say what you noticed: slow internet,
   mouse stopped, system froze, and when it was.
4. Open **Evidence and remedies** of the finding on top.

The program changes nothing by itself. Remedies are advice.

## How to read a finding

| Part | Meaning |
|---|---|
| Title | what is slow |
| Responsible | the program, service or device behind it, if it is known |
| Evidence | the measured values |
| Certainty | **Proven**: the kernel or the device says so itself. **Strong evidence**: several measurements agree. **Possible cause**: the measurements fit, but so would another cause. **Not enough evidence**: too little could be measured |
| Unknown | what could not be measured and could change the answer |

Three groups are kept apart: what is **going on now**, what is **at its limit
but no fault** (a full download uses the whole line, that is its job), and
**past events** from the system log.

An empty value never appears as zero. It says why it is missing: "not
permitted", "device asleep", "not reported by the system". `≥` means at least,
`~` means estimate.

## Pages

| Page | What it answers |
|---|---|
| Overview | Is something wrong? Who uses the computer most right now? |
| Smart Diagnosis | Why is it slow? |
| Network and Internet | Which program uses the line, to whom is it connected, is the delay in the Wi-Fi, the router or beyond? |
| Reports | How do I keep this, compare it later or show it to someone? |
| Repair Center | What would a repair plan do here, and which of its steps do I want? |
| Processor, Memory, GPU and VRAM, Disks and Storage | Load over time, temperature and its limit, clock, health, top users |
| Battery | Charge, power, health. Appears only if there is one |
| Hardware and Sensors | Every temperature and fan the system reports, with the limits named by the device |
| USB and Peripherals | What is connected, at which speed, what dropped out |
| Processes | All programs, as groups or as a tree. Right click for more |
| Services | systemd services with memory, processor time and log |
| Startup Applications | What starts with the computer and how long it took |
| Automatic Jobs | Timers, Cron jobs, file and socket watchers |
| System Errors | What went wrong, does it go on, what do the codes mean, what helps? |
| Crash Analysis | How did earlier sessions end, and what happened before? |
| Settings | Theme, language, refresh rate, size, about |
| Support Us | How can I support the work, if I want to? |

### Network page

- **Programs** shows traffic by application and service. Ordinary (TCP) traffic
  is measured. The kernel does not count UDP and QUIC by program (many video and
  browser connections use it), so that part is an estimate. **Count for 10
  seconds as administrator…** measures it; it needs `bpftrace`.
- **Connections**: click one to see its purpose, delay and the way to its
  server.
- **Delay and DNS** compares router, name server and internet.
- **Speed and capacity**: enter the speed of your contract, or run the speed
  test. It uses 25, 100 or 300 MB at most and names its server first.

### System Errors page

Records of the kernel, of systemd and of programs that belong together become
one card: the same device, service or program and the same kind of event.

- **Ongoing** is said only of what was checked just now: a service that is in
  the failed state, a file system that became read-only, or an error that wrote
  again within the last five minutes after several times before. A graphics card
  that hangs several times within a minute is ongoing while that lasts.
  **Repeating** happened at separate times, **past** happened once.
- **Not recovered**, in red, is an event of a device whose last recovery failed
  since the computer was started, with no later record that it worked. Serious
  events that were recovered stand below it and above everything smaller, even
  when they are over. Smart Diagnosis marks the first kind in the same way.
- Each card has the first and last time, the meaning of the codes, possible
  causes, what to do and what stays unknown. **Times** counts events apart from
  each other and their records: "1 time, 14 records" is one event the kernel told
  in 14 lines. If the log holds a record twice, the card names the copy, which is
  not counted. A record proves that
  something happened, not which part is broken.
- **Hardware**, **Recovery** and **Event id** appear on errors of devices and
  drivers. The device comes from the PCI list of the start the record is from,
  because addresses can change; if that list is gone, the card says that today's
  list was used. Recovery tells a single event, a repeated error, a failed
  recovery and a crash the kernel itself recorded apart. Where the log tells of no
  attempt to recover the device, the line is called **Outcome**. For graphics cards it
  counts events, timeouts, resets of one engine and resets of the whole card,
  each as worked, failed or without a recorded result. The same event ids stand
  in the reports.
- **Chain of events** puts a hang of the graphics, the resets and the programs
  that crashed around it in the order of time, and says how sure each tie is:
  **confirmed** (the records name the same card, or a process that is known to
  have run before the hang), **likely** (same process number and program, but the
  log does not tell when the process began) or **not verified** (only close in
  time). A tie shows which process
  crashed. It does not prove that the graphics card was the cause.
- **Program crashed** comes from the kernel, from `systemd-coredump` and from
  Apport, the crash reporter of Ubuntu. One crash that several of them recorded
  counts once. Crashes of one program at the same place are one card: the check
  that failed, the place in the program or the uppermost functions tell one from
  another, line numbers and addresses do not. A program that stopped itself
  (`int3`) is not called a segmentation fault. Reports of Apport are read without marking them as seen; those
  that cannot be read this way are left closed, and the page says how many.
- **Crashes of the desktop** also show what the same process wrote about the
  graphics before, whether the session ended, and which services fell with it.
  That the session ended is said only with a record of the login manager, of
  `systemd-logind` or of your systemd. Services are moved below the crash if they
  wrote that they lost the screen, or failed while the session ended; others that
  are only close in time stay cards of their own.
- **Graphics cards** tells on computers with several cards which one gave the
  picture at the start and which one the error is about.
- **Level and why** gives the reason of each level. Serious: the session ended,
  a device did not recover, data may be lost. Note: no visible effect.
- **Signs of harm** lists what was looked at before a warning of a driver is
  called harmless: did the device work, did it come only during setup, was there
  a reset, a timeout or an error counted. If one is missing, the page says that it
  is not clear.
- **Proven**, **Likely cause or effect** and **Unverified possibility** are kept
  apart on the page and in every report.
- **What to do** begins with steps without risk. Steps that change something say
  what they change and how to undo them. The program does none of them itself.
- **Same time** lists other errors within five seconds. That is a hint,
  not a cause.
- **Raw records** shows what the log has, word for word. **Kernel log** opens
  all warnings of the last seven days.
- **Show unimportant** adds one-time commands (`systemd-run`, `bwrap`), records
  from shutting down and warnings that show no fault. For a one-time command the
  card shows its command, and its application if the log or its path names one.

### Crash Analysis page

**Examine Last Crash** on the start page opens it with the latest unexpected end.
A session lasts from one start of the computer to its end; the log keeps them
apart by their boot ID.

- **Sessions** lists up to 25 of them. An end is **orderly** when the log has the
  steps of shutting down, and **unexpected** when it stops without them. A hard
  power-off by hand, a power cut and a freeze look the same in the log. It is a
  **recorded crash** only if the kernel wrote it down itself.
- **The last hour** counts back from the last record. Records of the same event
  within a minute are one step. If the clock was set back meanwhile, the order
  follows the kernel's own running time. Errors of disks, file systems, memory, heat
  and USB are in it as well, but are not offered as possible causes.
- **Possible causes** are candidates, ordered by the kind of event, its outcome
  and how close to the end it was. Each says what speaks for and against it. That
  something came before a crash does not prove that it caused it.
- **Devices** in the records are named from the PCI list of that very start,
  because addresses can change from one start to the next. If the match with
  today's devices is not certain, the page says so.
- **After the restart** shows the first ten minutes of the next session apart
  from the one that crashed.
- **Shared events** compares the last hour before all unexpected ends with the
  orderly sessions. What happens in orderly sessions as well does not lead to a
  crash by itself.
- **Setup** shows firmware, drivers, memory speed, PCIe power management and disk
  counters with the source of each value, and compares the time before and after a
  change. See below.
- **Last records** has the last lines of all programs, word for word.
- **Crash report** opens the Reports page with that kind chosen.

If earlier sessions cannot be read, or the log does not go back far enough, the
page names that. No unexpected end in the log does not mean there was none.

#### Comparing before and after a change

A new BIOS version, microcode or kernel is found in the log by itself. Anything
else is known only if you tell it:

- **Save this setup** keeps the present values. Press it before you change
  something; the next analysis then finds every difference, and disk counters show
  the increase instead of the number since the disk was made.
- **Report a change** takes a change you made yourself. It is marked as reported by
  you, and the value of today is checked where it can be measured.

Both are kept in `~/.local/state/kitt-system-doctor/setups.json` on this computer.
Changes within a day form one group, because their effects cannot be told apart. The
text below it says how likely such a quiet time is even if nothing had changed. No
crash since a change is a good sign at most, never a proof.

#### Black box

The log tells what programs and the kernel wrote, but not how hot, loaded or
starved the computer was in the minutes before it ended. The black box keeps
that. It is a small recorder of its own that is **off** until you start it, and it
goes on when the window is closed.

- **Start** and **Stop** are on the **Black box** part of the page; both show the
  exact command first. **Start by itself** makes it start when you log in; that is
  off as well until you choose it. Nothing needs an administrator.
- Every 5 seconds it takes the load and temperature of the processor, memory and
  swap, how long work waits for memory and disk, the load of the disks, the load,
  memory, temperature and power of graphics cards, how PCI devices sleep, and
  error messages of the kernel. No names of programs, no windows, no files, no
  network traffic.
- A sleeping graphics card is not woken; it has no values then. Values of
  NVIDIA cards and the load of Intel graphics are not taken: the one needs a driver
  library larger than the recorder, the other a look at every process.
- Each start of the computer has a file of 0.44 MB that is used in a circle and
  holds the last 30 minutes. The ten latest runs that ended in order are kept,
  those that did not are kept longer, and all together never take more than 50 MB.
  They are in
  `~/.local/state/kitt-system-doctor/black-box/`, readable only for you; delete
  them there if you do not want them.
- Measurements reach the disk every 10 seconds, at once after an error of the
  kernel. **In a freeze or a power cut the last seconds can be missing.**

After an unexpected end the session on the **Sessions** part shows curves up to
the last measurement, and the evidence names what stood out: a device that never
came back from sleep, a driver that stopped answering, heat, memory that ran out.
Messages of the kernel that did not reach the log are added to the time line and
counted. These are observations, not proven causes. No recording does not mean there was no
fault.

### Reports page

**Generate Report** on the start page opens it. Choose a kind, look at the
preview, then save or copy.

- **Kinds**: full system, problems only, network, hardware, system errors,
  crashes, processes and services, a single finding, or sections of your choice.
- **Measurement**: from what the window has already measured, or over 10
  seconds, 30 seconds, 1 or 5 minutes with averages. A running measurement can
  be cancelled. No speed test and nothing that needs an administrator is
  started. **Also measure network latency** sends a few small packets and is off
  by default.
- **Period of error records**: 1 hour to 30 days.
- **Formats**: Markdown, PDF, Excel, JSON and plain text. Files are made on this
  computer, in your documents folder unless you name another one, and only you
  can read them. An existing file is never overwritten.
- **Personal details** are replaced by placeholders such as `[user-1]` or
  `[public-ip-2]`; the same placeholder means the same thing throughout the report. You
  can switch this off after a warning. Text that looks like a password or an
  access key is removed either way. Read the preview before you pass a report
  on: free text of other programs may hold personal words that no rule
  recognises.
- **Copy for AI** puts a request and the report on the clipboard. The program
  contacts no such service; you decide where to paste it.
- **Compare** needs two reports saved as JSON, for example before and after a
  repair. It lists problems that are gone, that remain and that are new, and the
  differences in use. If the two were measured in different ways or for
  different times, it says so and gives no difference. A problem that is not
  seen the second time is not proven to be solved.

- **Ask AI for a Solution** adds what an assistant needs to write a repair
  plan: the actions the program knows, the targets on this computer and the file
  format. Copy or save the request, or save the `.ksdreport` file beside it.
  Nothing is sent. Together with the Repair Center this is the **AI Repair
  Bridge**: you carry the request to the assistant of your choice and its plan
  back, and the program checks the plan on this computer.

### Repair Center page

Takes a repair plan (`.ksdrepair`) an assistant or a person wrote. Drop the file
on the window, type its path, or copy the answer of the assistant and choose
**Paste from clipboard**. Loading a plan starts nothing.

1. The program checks the file. A plan with anything unknown in it is refused as
   a whole, with a list of what is wrong that you can give back to the assistant.
2. It checks that the plan belongs to this computer and to a report of the last
   24 hours, measures for 10 seconds and looks every target up again. A process
   that has ended is not mistaken for another one with the same number.
3. Every step shows its purpose and benefit as the plan tells them, and the
   target, risk, change, command and way back as the program itself found them.
   Some steps are blocked, with the reason: a service the session, the network or
   the protection of the computer depends on, one with a start or stop still
   waiting, or a process that belongs to a container. Others that would stop
   along are named.
4. Choose **Select** or **Reject** for each step; nothing is selected
   beforehand. **Apply the selected** shows everything once more and waits for
   your approval. A step that needs an administrator asks for the password of
   the system. systemd waits about 25 seconds for it; after that the step is
   skipped.
5. The steps run in order. If one fails, those that depend on it are skipped.
   **Stop** lets no further step begin.
6. The program measures again and shows the values before and after, and which
   problems are gone, continue or are new. That a step succeeded does not mean
   that the problem is solved. The result can be saved as `.ksdresult`.

**Undo** puts back what a step changed; under **Changes made** also later. What
cannot be undone, such as a restart, says so before you approve it. A setting that
somebody changed since, or a stop that would take other services along, is left
as it is, and the program says so. The formats
are described in [File formats](FILE-FORMATS.md).

## Actions

Ending a program, stopping, starting or restarting a service, turning a startup
entry off: each opens a window with the effects and the exact command. Nothing happens before you approve. Services your
session or network depends on ask for a second tick. The system asks for the
administrator's password where it is needed.

"Force kill" loses unsaved work. Try "End task" first.

## Command line

```sh
ksd-cli diagnose                            # why is it slow, about 12 seconds
ksd-cli diagnose --symptom internet --speed-down 40
ksd-cli diagnose --symptom freeze --time 19:40-19:51
ksd-cli summary                             # state of the system
ksd-cli network 3                           # TCP use by service and process
ksd-cli latency                             # answer time of the router
sudo ksd-cli udp 10                         # UDP/QUIC by program
ksd-cli report --file report.pdf            # the ending chooses the format
ksd-cli report --kind network --seconds 30 --format md
ksd-cli report --kind crash --file crash.pdf  # how earlier sessions ended
ksd-cli report --for-ai                     # request and report, ready to paste
ksd-cli report --compare before.json after.json
ksd-cli plan --request --file request.md    # what an assistant needs to write a plan
ksd-cli plan solution.ksdrepair             # check a plan; changes nothing
ksd-cli black-box status                    # is it running, what has it kept
ksd-cli black-box start                     # also: stop, enable, disable
ksd-cli black-box run --seconds 600         # record in this terminal, without a service
```

The language follows the system (`LANG`): Turkish or English. Command names work
in both languages in either setting.

## Good to know

- A sleeping graphics card is not woken to measure it.
- With the window closed nothing keeps running.
- **Copy report** puts the diagnosis on the clipboard. It can contain names and
  addresses; read it before you post it, or use a report, which replaces them.
