# Cases of graphics faults

Test data only; no part of the program reads it.

| Folder | What it holds |
|---|---|
| `recorded/` | Taken from the log of real hardware and made anonymous |
| `synthetic/` | Written by hand from the messages in the source of the drivers. **Never seen on real hardware by this project** |

A synthetic case proves that the program handles the words of a driver. It does
not prove that a driver writes them in this order. So far only AMD has a
recorded case; Intel and NVIDIA have none.

## Form

`#:` begins a line of the head, `#` a remark. A record is
`BOOT PRIORITY SECONDS PROGRAM: MESSAGE`, as for `faults::from_case`. The end of
a program by a signal is `PROGRAM{crash=SIGNAL pid=N …}: ended by a signal`, with
these further words where they are known:

| Word | Meaning |
|---|---|
| `started=` | Second at which the process began |
| `report=` | `kept`, `skipped` or `none`: whether the crash reporter kept a report |
| `touched=` | Second at which the file of the report was last written to |

| Line of the head | Meaning |
|---|---|
| `source` | Where the messages come from |
| `real-hardware` | `yes` only in `recorded/` |
| `gpu ADDRESS DRIVER …` | What a correct reading finds for this card |
| `link BOOT/PID …` | How a crash belongs to the hangs of the graphics |

## What is counted

The numbers are independent; none may be concluded from another.

- **events**: times a card hung or was lost; more than 60 s apart counts anew.
- **timeouts**: records of the driver that work did not end in time.
- **engine**, **full**: resets of one ring or engine, and of the whole chip, as
  `worked/failed/no answer`. No answer in the log is not a failure.
- **outcome**: how the last recovery ended; `unknown` when the log does not say.

## Links

- **confirmed**: same start of the computer, same number and program, the
  process ran before the hang and crashed after it.
- **likely**: the same, but nothing tells when the process began. Its number may
  have been given out again.
- **near**: within two minutes of a hang and nothing more.
- **apart**: none of these.

A link says which process it was, never that the graphics made it crash.

## Private data

Process numbers are 41000 to 41999, cards sit at `0000:a0` to `0000:af`, times
are seconds below 100000 and programs are called `demo` or `other`, except for
the well-known ones of the recorded case. Paths, names of computers and users,
addresses of the network and serial numbers do not belong here.
`gpu_tests.rs` checks this.
