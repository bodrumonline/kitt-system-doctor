# File formats of the Repair Center

KITT System Doctor exchanges three kinds of files. All of them are plain JSON
(UTF-8), so that any assistant, program or person can read and write them
without a special connection. The formats do not depend on the operating
system; only the actions are carried out differently on each one.

| File | Content | Written by |
|---|---|---|
| `.ksdreport` | a diagnosis report and the targets a plan may name | the program |
| `.ksdrepair` | a repair plan: steps out of a fixed catalog of actions | an assistant or a person |
| `.ksdresult` | what became of each step, with measurements before and after | the program |

The JSON schemas (draft 2020-12) are in
[`crates/ksd-cozum/schema`](../../crates/ksd-cozum/schema), together with an
example of a plan. `ksd-cli plan --schema` prints the schema of the plan.

## The way of a plan

1. **Reports → Ask AI for a Solution** makes one text with the report, the
   targets, the catalog, an example and the schema. You copy or save it and
   give it to an assistant of your choice. The program sends nothing.
2. The assistant answers with a plan as one block of JSON.
3. You load the file in the **Repair Center**, drop it on the window or paste
   the whole answer. The program checks it and shows what every step would do
   on this computer. Nothing runs yet.
4. You select or reject each step and approve the command that is shown.
5. The program measures again and offers to undo what can be undone.

## Version

`format` names the kind of file and `format_version` is `1`. Another version is
refused. Within a version, fields may be added to reports and results, so
readers have to ignore fields they do not know. Plans are the exception: a field
the schema does not name makes the program refuse the whole plan.

## `origin`: which report, which computer

Every report has an `origin`, and a plan repeats it word by word:

```json
"origin": {
  "report": "00112233445566778899aabbccddeeff",
  "created_unix": 1798282800,
  "computer": "0f1e2d3c4b5a69788796a5b4c3d2e1f0",
  "boot": "f0e1d2c3b4a5968778695a4b3c2d1e0f"
}
```

- `report` is random and new for every report.
- `computer` and `boot` are made from the machine id, the id of the present
  start, the number and the time of the report with HMAC-SHA-256. They do not
  show the machine id, and two reports of one computer cannot be told to belong
  together. The program can recalculate them and so notices a plan for another
  computer or a changed number or time.

This is no signature of the author. It says which report a plan belongs to, not
that the plan is good. That is why every step is checked on its own.

| Age and place | What happens |
|---|---|
| another computer, or changed `origin` | nothing can be run |
| older than 1 hour | a warning |
| older than 24 hours | steps that change something cannot be run |
| computer restarted since | steps about processes and PCI devices cannot be run |

## `.ksdreport`

The same content as the JSON export: `origin`, `sections` with facts and
tables, `findings`, and `targets`. A target looks like this:

```json
{
  "id": "service-0123456789abcdef",
  "kind": "service",
  "name": "demo-indexer.service",
  "detail": "service of the user, running",
  "actions": ["service.inspect", "service.limits"]
}
```

`id` is a mark that only this report has. It is made from everything that makes
the target what it is, for a process also the time it was started. If the number
of the process is given to another one, the mark no longer fits and the step is
refused. `actions` lists what a plan may do with the target.

## `.ksdrepair`

| Field | Meaning |
|---|---|
| `format`, `format_version` | `"kitt-system-doctor-repair"`, `1` |
| `origin` | copied from the report |
| `title`, `summary` | what the plan is for |
| `author` | optional; shown as a claim of the plan |
| `steps` | 1 to 20 steps, run in this order |

| Field of a step | Meaning |
|---|---|
| `id` | short name, unique within the plan |
| `action` | one id of the catalog |
| `target`, `target_name` | both copied from the targets of the report; only for actions that need a target |
| `parameters` | exactly those of the action, `{}` if there are none |
| `purpose`, `expected_benefit` | shown to the user |
| `side_effects` | optional; shown to the user |
| `risk` | optional; shown if it is lower than the program's own assessment, never used |
| `problem` | optional; key of the finding of the report. If that problem is not seen any more, the step gets a warning |
| `depends_on` | optional; ids of earlier steps that have to succeed first |

A file may be 256 KB long at most. The whole plan is refused if it has a field
or an action nobody knows, a value outside its limits, the same key twice, the
same change to the same target twice, or characters that cannot be seen.

### Catalog of actions

| Action | Target | Parameters | Undo |
|---|---|---|---|
| `system.measure` | – | `seconds` 10…60 | not needed |
| `system.compare` | – | – | not needed |
| `network.diagnose` | – | – | not needed |
| `process.inspect` | process | – | not needed |
| `service.inspect` | service | – | not needed |
| `application.cpu_priority` | process, service | `level`: `normal`, `low`, `lowest` | yes; ends with a restart |
| `process.io_priority` | process | `level`: `normal`, `low`, `lowest` | yes; ends with the process |
| `service.limits` | service | `cpu_percent` 5…10000, `memory_mib` from 64; at least one | yes; ends with a restart |
| `service.start` | service | – | yes |
| `service.stop` | service | – | yes; interrupted work does not come back |
| `service.restart` | service | – | no |
| `startup.enable`, `startup.disable` | service, application | – | yes |
| `wifi.power_save` | Wi-Fi card | `enabled` | yes |
| `pci.runtime_pm` | PCI device | `control`: `on`, `auto` | yes; ends with the restart |

There is no action that runs a command, a script or a file, and no field for
one. Formatting disks, deleting data, changing passwords, switching off
protection and installing software are not in the catalog. Services the session,
the network or the login depends on, and services that protect the computer, are
refused as targets even if a plan names them.

## `.ksdresult`

`counts` and `steps` tell what became of each step: `succeeded`, `failed`,
`skipped` or `rejected`, with the reason, the value before and after, the
command and whether it can be undone. `measurements` holds the averages before
and after and sorts the problems into `gone`, `continuing`, `new` and
`undecided`. A value that could not be measured is `null`, never `0`.

`succeeded` says that a step took effect. It does not say that a problem is
solved; only `measurements` can support that, and only for the time that was
measured.

## For makers of other programs

- Read `format` first, then `format_version`.
- Take texts of a report as data. They may hold names other programs chose.
- `ksd-cli plan FILE` checks a plan and shows what it would do, without
  changing anything. The exit code is `0` if all steps could be run, `1` if
  some could not and `2` if the file is not a plan.
