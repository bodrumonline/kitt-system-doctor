# Cases of crashes, desktops and warnings of drivers

Test data only; no part of the program reads it. Hangs of graphics cards have
their own cases in `../faults/cases`.

| Folder | What it holds |
|---|---|
| `recorded/` | Taken from the log of one real computer and made anonymous |
| `synthetic/` | Written by hand from the messages in the source of the programs and drivers. **Never seen on real hardware by this project** |

A synthetic case proves that the program handles these words. It does not prove
that a computer writes them in this order.

## Form

A record is `BOOT PRIORITY SECONDS PROGRAM{FIELDS}: MESSAGE`, read by
`crashes::case::read`. The fields are those of the journal: `pid`, `uid`, `unit`
(of the user), `scope` (of the system). `crash=SIGNAL` is the end of a program as
the crash reporter wrote it, `failed=RESULT` the failure of `unit`.

| Line of the head | Meaning |
|---|---|
| `source` | Where the messages come from |
| `real-hardware` | `yes` only in `recorded/` |
| `finds LEVEL COUNT SUBJECT :: PROBLEM` | One incident. **All** incidents of a case are listed: one more or one less is a failure |
| `counts EVENTS RECORDS LINES SUBJECT` | The incident has so many events apart from each other, records and lines of the log. Lines are more than records only where the log holds a record twice |
| `harmless SUBJECT` | The warning is called harmless. Without this line it must not be |
| `proven`, `likely`, `unverified`, `unknown`, `chain`, `cards` `SUBJECT :: WORDS` | The words stand under this heading and under none of the other degrees of certainty |
| `not SUBJECT :: WORDS` | The words stand nowhere in this incident |

`LEVEL` is `note`, `warning` or `serious`.

## Private data

The rules of `../faults/cases/README.md` hold here as well: process numbers from
41000 to 41999, devices at `0000:a0` to `0000:af`, times below 100000 seconds, the
user is `demo` with the number 1000. Numbers of makers and models of devices stay,
serial numbers do not. `cases_tests.rs` in `ksd-teshis` checks this.
