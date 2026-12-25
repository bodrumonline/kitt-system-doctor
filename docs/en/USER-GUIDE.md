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
| Processor, Memory, GPU and VRAM, Disks and Storage | Load over time, temperature and its limit, clock, health, top users |
| Battery | Charge, power, health. Appears only if there is one |
| Hardware and Sensors | Every temperature and fan the system reports, with the limits named by the device |
| USB and Peripherals | What is connected, at which speed, what dropped out |
| Processes | All programs, as groups or as a tree. Right click for more |
| Services | systemd services with memory, processor time and log |
| Startup Applications | What starts with the computer and how long it took |
| Automatic Jobs | Timers, Cron jobs, file and socket watchers |
| System Errors | What went wrong, does it go on, what do the codes mean, what helps? |
| Settings | Theme, language, refresh rate, size, about |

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
  again within the last five minutes after several times before. **Repeating**
  happened at separate times, **past** happened once.
- Each card has the first and last time, the count, the meaning of the codes,
  possible causes, what to do and what stays unknown. A record proves that
  something happened, not which part is broken.
- **Same time** lists other errors within five seconds. That is a hint,
  not a cause.
- **Raw records** shows what the log has, word for word. **Kernel log** opens
  all warnings of the last seven days.
- **Show unimportant** adds one-time commands (`systemd-run`, `bwrap`), records
  from shutting down and warnings that show no fault. For a one-time command the
  card shows its command, and its application if the log or its path names one.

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
```

The language follows the system (`LANG`): Turkish or English. Command names work
in both languages in either setting.

## Good to know

- A sleeping graphics card is not woken to measure it.
- With the window closed nothing keeps running.
- **Copy report** puts the diagnosis on the clipboard. It can contain names and
  addresses; read it before you post it.
