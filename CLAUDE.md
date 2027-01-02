# CLAUDE.md

Guidance for working on **KITT System Doctor** — a local performance monitor
for Linux that is meant to explain *why* a machine is slow. Forked from rproc
(MIT, see `LICENSE` and `NOTICE.md`; never edit the text of `LICENSE`). Conventions below keep changes consistent.

## Project shape

- Rust **edition 2024** workspace. The window is `Slint` with the **software
  backend** (no GPU context, lowest resident footprint).
- Layout:
  - `crates/ksd-olcum` — measurement. No UI, no side effects on the system.
  - `crates/ksd-eylem` — actions the user asked for (signals, services,
    startup entries, the UDP/QUIC counter). Nothing here runs on its own.
  - `crates/ksd-arayuz` — the window (binary `ksd`): `src/app.rs` owns the
    sampler, state and callbacks; `src/ui/` maps a `Snapshot` into Slint
    models; `ui/*.slint` draws.
  - `src/ui/confirm.rs` holds the only way from the window to `ksd-eylem`;
    `src/ui/task.rs` runs anything that can block on its own thread.
  - Pages are numbered in `ui::tab`; `ui/sidebar.slint` groups them. Device
    pages (`tab::CPU`, `MEMORY`, `GPU`, `DISKS`, `BATTERY`, `NETWORK`) share
    `ui/performance`, the network centre adds `ui/network`.
  - `crates/ksd-cli` — measurements on the command line (Turkish/English).
  - `crates/ksd-teshis` — diagnosis. `observe.rs` gathers an `Evidence`,
    `rules/*.rs` turn it into findings without touching the system, so every
    rule can be tested with invented evidence. Depends only on `ksd-olcum`.
  - `crates/ksd-rapor` — reports. `gather.rs` collects a `Raw`, `build/` turns it
    into a `Doc`, `write/` writes that as Markdown, text, JSON, XLSX or PDF.
    `compare.rs` works on two saved JSON reports. Used by window and `ksd-cli`.
  - `crates/ksd-cozum` — repair plans, platform neutral: the three open formats,
    the catalog of actions, the engine and the schemas. Knows no operating system.
  - `crates/ksd-cozum-linux` — carries the plans out on Linux through `ksd-eylem`
    (`machine.rs`), notes former settings (`diary.rs`) and undoes them.
  - `crates/ksd-kutu` — the black box: the only thing that runs without the window,
    and only after the user started it (`ksd-cli black-box`, user unit
    `packaging/systemd/ksd-black-box.service`). `ksd-olcum::tape` is its file.
- `docs/en` and `docs/tr` hold the user documents; change both in the same
  commit. The other documents in `docs/` are Turkish. No private service names,
  addresses, serial numbers or host names in them or in test data.
- `packaging/deb/build.sh` makes the Debian package; only its output may be
  given to others (it removes build paths and pins font and glibc).

### Measurement rules

- **Never show an unmeasured value as zero.** Use `Reading` with a `Why`;
  totals with missing parts are `Total { partial: true, .. }`.
- Divide counters by the time that really passed, never by the configured
  interval.
- **Do not wake or keep awake a sleeping GPU.** Check `runtime_status` first;
  load, power, clock and temperature reads restart its autosuspend timer (see
  `gpu/rest.rs`). Do not read hwmon chips you do not need.
- Do not touch network or cloud mounts.
- A limit of the processor's temperature comes from its driver or from the
  manufacturer's page for exactly that model (`cpu_temp::PUBLISHED`), never from
  a guess. A high temperature is not throttling; only a counter proves that.
- Compare values only over the same time: `Snapshot::processes_load` belongs to
  the process list, `system.cpu_total` to the last interval. Processes that
  ended meanwhile are charged to their unit, but are in no list.
- A process is `ProcId` (PID + start time). Signal it through
  `ksd_eylem::process::signal`, never by bare PID.
- No daemon but the black box, no telemetry, no outside requests. `latency::ping`, name lookups,
  the route trace and the speed test run only on demand. A speed test counts
  only transfers curl itself reports as good.
- The start page scans processes and connections every 15 s (`OVERVIEW_LIST`),
  device pages every 5 s (`DEVICE_LIST`) without connections; those cost most
  and are otherwise read every 2 s, on the network page every 3 s. Graphics
  card sensors are read every 3 s. This keeps the idle window below 0.5 % of a
  core; measure again before shortening them.
- A card without a driver, a virtual one and a silent one are not idle ones:
  see `gpu::Form` and `gpu/scan.rs`.
- `sleep::Sleep` tells that the computer slept: graphs get a gap, findings from
  before are dropped.
- `route::out` asks over IPv4 and IPv6; only `Why::NoTarget` means no route.
- `Unit::hidden` marks processes outside our own sandbox; conclude nothing
  from their absence.
- Changes to `udp::COUNTER` need a count against traffic of known size, first in
  an offline virtual machine; see `docs/YETKILI-OLCUM-TEST-PLANI.md`.
- UDP is an estimate: link total minus TCP, checked against the packet
  counter. What neither explains is "unmeasured", not UDP.

### Action rules

- Every change goes through `ui::confirm`: it shows the effects read from
  systemd and the exact command, and only the user's approval runs it. Never
  call `ksd_eylem` from a callback directly.
- Effects that could not be read keep the approval button disabled. Units the
  session or network depends on (`service::critical`) need a second tick.
- The window never runs as root. What needs root is one command through
  `pkexec` with an end time (`ksd_eylem::counter`), or polkit's own question
  from `systemctl`.
- Live tests use only units they create themselves, named `ksd-test-…`.

### Diagnosis rules

- A finding names problem, responsible process or service, measurements,
  effect, certainty, what stays unknown, and remedies. Remedies are advice;
  nothing is changed for the user.
- `Certainty::Proven` is for what the kernel or device states itself. Anything
  another cause could also produce is `Likely`. Never name a hardware fault or
  an empty battery without a reading.
- A finding about this moment must not outlive it: `State::grow_old` marks it as
  earlier once its cause is gone or it is two minutes old.
- `Standing` separates what is going on now from events in the log; only the
  former may change the overall state. The one exception is
  `finding::UNRECOVERED`: a device whose last recovery failed in this start keeps
  the lamp from being green. High usage alone is not a fault.
- Keep estimate, candidate process and proven culprit apart in every text.
- A missing measurement must lower the certainty, never count as "no load".
- Every rule needs a case that triggers it and look-alikes that must not. Unit
  tests alone missed real defects: also reproduce the case with real traffic in an
  isolated network or a real, limited load on the hardware.

### Rules for system errors (`ksd-teshis::incidents`)

- `ksd-olcum::records` reads the fields of the journal, `incidents` groups them;
  neither touches the system. `cargo run -p ksd-teshis --example incidents`
  prints the result for this computer; never copy that into tests or documents.
- `State::Ongoing` needs a check at this moment or a spread of records up to
  now. An old record alone never does.
- Faults of devices, drivers and the kernel have one model,
  `ksd-olcum::faults`: `line.rs` reads one message, `mod.rs` groups them by
  start, class and device, `ksd-teshis::faults` has the words. Every page and
  report uses it. A new rule needs its real message in `line_tests.rs` and must
  leave `healthy.txt` silent.
- Hangs of graphics cards are read by `faults/gpu`, one vendor-neutral model.
  Events, timeouts, engine resets and full resets are counted apart and per card;
  a reset without a recorded result is neither worked nor failed. Each case in
  `faults/cases` says whether it is `recorded` or `synthetic`; only the former may be
  called tested in documents (`HARDWARE.md`, `DONANIM.md`).
- Every distance in time and every count that decides something stands in
  `faults/limits.rs`, nowhere else.
- `faults/bonds.rs` ties crashes to hangs. `Confirmed` needs the same start,
  process number *and* the life of the process; without its start time it is
  `Likely`, and closeness in time alone is `Near`. No text calls a tie a cause.
- `ksd-olcum::crashes` merges Apport, `systemd-coredump` and the kernel into one
  crash each. Files in `/var/crash` are opened only with `O_NOATIME`, because
  Apport takes a report that was read for seen. If that is refused, the report
  stays closed and is counted as a `Gap`; never fall back to an ordinary read, also
  not in scripts or while debugging.
- A crash has a signature, `crashes::sign`: what failed and where, without line
  numbers, addresses or process numbers. The same signature is one incident.
- `crashes::desktop` keeps a crash of the desktop, the end of the session and the
  services that fell apart. The session ended only with a record of its own
  (`Witness`); a service belongs to the crash only with a `Tie`, never by time alone.
- A warning is harmless only by `faults::Harm::none`, never by its words. A new
  class that can be harmless is added to `harm::weighed`.
- The level of an incident comes from `incidents/level.rs`, with its reasons.
  Inferences stand in `likely` or `causes` and say "probably" in both languages.
- `ksd-olcum/src/cases` holds whole logs, `recorded` or `synthetic`, with all they
  must show; a new rule gets a case that triggers it and a look-alike.
- `texts::unrecovered` decides for incidents and diagnosis alike what is shown as
  not recovered. It is no `State::Ongoing`: nothing was measured now.
- A PCI address means something only within its own start; `Match` says where
  the device is known from. Never say "no errors" while `Faults::unsorted` or an
  unreadable log is left unmentioned.
- `minor` keeps one-time units and harmless warnings behind real errors. Units
  that ran out of memory or crashed, mounts and targets are never minor.
- Things at the same time are named together, not as cause and effect.

### Rules for crash analysis (`ksd-teshis::crash`)

- Sessions are kept apart by boot ID, ordered by the kernel's running time
  (`up`), never by the wall clock alone. What the restart wrote belongs to the
  next session.
- No record of a shutdown means "unexpected end", not "crash"; only a record of
  the kernel or a dump makes it `Ended::Crashed`.
- A suspect is a candidate with reasons *and* doubts. `Certainty::Proven` needs a
  record of the crash itself. Count an event in orderly sessions as well before
  calling it shared by crashes.
- An analysis without a crash is grey, not green.
- `ksd-olcum::setup` reads the setup, `ksd-teshis::setup` compares. What only the
  user told is never shown as measured, several changes within a day are never told
  apart, and a quiet time is never called a solution. A counter is shown as a number
  and as an increase, never the one for the other.
- `ksd-rapor::history` holds saved setups and reported changes; only a button
  writes it, and a damaged file is not written over.

### Rules for the black box (`ksd-kutu`, `ksd_olcum::tape`)

- Off by default, never enabled by the package, no root, no network, no copy of what
  the log already keeps but messages of the kernel, which a crash can cut off.
- Every source has a thread and two seconds; one that hangs costs only its own values.
- Budget: under 0.2 % of one core, 15 MB of memory, one file of fixed size per run and
  50 MB in all. Measure writes in `/proc/PID/io` after each change of the format:
  large pages of the cache can turn 1 KB into 256 KB.
- A line has its own checksum, so a torn write costs one measurement. A new field needs
  a new number in the first line of the file; old files must stay readable.
- `crash::recording` states what was measured. It never names a cause, and a missing
  recording is said, never taken for a quiet end.

### Rules for reports (`ksd-rapor`)

- Every text reaches a file, the preview or the clipboard only through
  `privacy::Scrub`. Secrets are removed even with anonymisation switched off. A
  new field needs a test with invented private data in `privacy_tests.rs`.
- Present, repeating and past problems stay apart (`doc::When`), and so do
  proven, likely and candidate.
- No averages of single readings; `compare.rs` gives no difference between
  measurements of another method or length.
- Section, table and column ids are the interface of the JSON format. Do not
  rename them without raising `format_version`.
- A report starts no speed test, nothing that needs an administrator and no
  packet unless the user ticked the delay measurement.
- Cells of a spreadsheet are strings or numbers, never formulas.

### Rules for repair plans (`ksd-cozum`, `ksd-cozum-linux`)

- A plan is hostile input. An action is one entry of `catalog::CATALOG` with
  bounded parameters; never add one that takes a command, a path or free text.
- What the plan says about risk, target name or benefit is shown, never used.
  Risk, effects and command come from `Machine::preview`.
- Targets are looked up again by their mark before every step (`Real`), and a
  step whose `Preview::state` changed since the approval is not run.
- The former setting is on the disk before anything changes; without the note
  there is no change. `undo.rs` accepts only notes this program could have
  written and only undoes what still stands as it left it.
- `pci.runtime_pm` writes one device's `power/control` and nothing else. BIOS,
  memory speed, firmware, drivers and system-wide power management are off limits.
- `ksd-cli plan` only checks. Applying is left to the window and `ui::confirm`.
- Changing the catalog or a limit changes the schema: run
  `KSD_WRITE_SCHEMA=1 cargo test -p ksd-cozum` and update `FILE-FORMATS.md` and
  `DOSYA-BICIMLERI.md`. Nothing may be renamed without raising `FORMAT`.

### Text

- All visible text exists in Turkish and English: `t("Türkçe", "English")` in
  Rust, `Lang.tr ? "…" : "…"` in markup, `text!` in `ksd-teshis`. Tests fail on
  text in one language only and on characters without a glyph.

### Slint / software-renderer gotchas

- The software renderer can't take a dynamic `Path.commands` string, and `for`
  is not allowed inside a `Path`. Graphs are therefore painted in
  `ui/graph.rs` from exactly 60 values; unmeasured samples become `GAP`, never
  NaN.
- Don't replace a list's `ModelRc` every tick (it recreates delegates and drops
  in-flight clicks); reconcile a persistent `VecModel` in place via
  `ui::model::sync`.
- Use `Scroll` and `ListView` from `widgets.slint`, never those of
  std-widgets, around content that changes with every sample: the std thumb animation restarts on each layout
  change and repaints the window without end.
- Measure CPU with one visible window at a time; covered windows do not paint.
- `Rectangle`'s `color` is reserved; name custom color props something else.

## The hygiene loop — run before every commit

CI runs `fmt`, `clippy`, `test`, and `build`, all with `RUSTFLAGS="-D warnings"`.
Mirror that locally so nothing fails after push:

```sh
cargo fmt --all                              # format (CI checks with --check)
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features --locked
cargo build --release --locked
```

- **Warnings are errors.** CI sets `-D warnings`; do not merge code that warns.
  Don't blanket-`#[allow(...)]` to silence clippy — fix the cause, or add a
  narrowly scoped allow with a comment explaining why.
- **`--locked` is mandatory.** `Cargo.lock` is committed and CI builds with
  `--locked`. Never let a build silently update the lockfile; if you change
  deps, commit the updated `Cargo.lock` in the same change.
- Run `cargo fmt` before committing — the `Format` job fails on any diff.

## Dependencies

- Add deps deliberately; this is a lean monitor. Prefer the standard library
  and existing crates over pulling in new ones.
- Pin sensible versions in `Cargo.toml` and keep `default-features = false`
  with explicit feature lists where the project already does (see `slint`,
  `image`, `resvg`). `slint` is pinned to an exact version and enables only
  `backend-winit`, `renderer-software` and `software-renderer-path`; `resvg`
  drops its `text` feature (icons are shapes, and `text` would pull `fontdb` +
  system fontconfig).
- **System build deps:** Slint's winit/font stack links `fontconfig` on Linux,
  so building needs `libfontconfig1-dev` (plus `libxkbcommon-dev`, `libx11-dev`,
  `libxcb1-dev`, `libwayland-dev`). The CI/release workflows install these; keep
  them in sync if the dep set changes. No OpenGL dev package is needed (software
  renderer).
- After any dependency change: `cargo build --locked`, run
  `scripts/third_party.py`, and commit the resulting `Cargo.lock` and
  `THIRD-PARTY-LICENSES.txt`.
- The release profile is tuned for a small binary (`lto = "thin"`,
  `codegen-units = 1`, `strip`, `panic = "abort"`). Don't undo these casually —
  note that `panic = "abort"` means no unwinding, so don't write code that
  relies on catching panics.

## Rust conventions

- **Error handling:** use `anyhow::Result` with `?` for fallible paths
  (`anyhow` is the project's error crate). Add context with `.context(...)`
  rather than bare `?` when the failure site would otherwise be ambiguous.
- **No panics on the hot path.** This is a long-running UI sampling at a fixed
  cadence — avoid `unwrap()`/`expect()` on values that depend on the live
  system (process lists, GPU handles, file reads). Reserve `expect()` for
  genuine invariants and give it a message that states the invariant.
- **`unsafe`:** the crate uses `libc` for some syscalls. Any `unsafe` block
  must carry a `// SAFETY:` comment justifying it. Keep `unsafe` minimal and
  wrapped in a safe API.
- **Don't block the UI thread.** Sampling that can stall (disk, NVML, process
  enumeration) runs on the sampler thread; the UI only reads the published
  `Snapshot`. Keep blocking work out of the timer tick and Slint callbacks so
  the event loop stays responsive.
- Follow existing idioms: borrow over clone where cheap, iterators over manual
  loops, `match` over nested `if let` when it reads clearer. Match the
  surrounding code's naming and comment density.

## Comments & docs

- **Self-explanatory code first.** Clear names and small functions beat
  comments. If a comment is needed to explain *what* code does, rename or
  refactor instead.
- Keep comments sleek and rare. Comment only the *why* behind a non-obvious
  decision (see the `panic = "abort"` note in `Cargo.toml`) — never the *what*.
  Avoid comment blocks and section banners.
- A short `///` on a public item is fine when the name alone isn't enough;
  don't document the obvious.

## Tests

- **Keep tests in separate files, not inline with the working code.** Don't
  write `#[cfg(test)] mod tests { ... }` at the bottom of a source file.
  Instead declare the test module and point it at its own file:

  ```rust
  // in processes.rs — one line, no test bodies here
  #[cfg(test)]
  #[path = "processes_tests.rs"]
  mod tests;
  ```

  ```rust
  // in processes_tests.rs — the tests live here
  use super::*;

  #[test]
  fn sorts_by_cpu_descending() { /* ... */ }
  ```

  This keeps the working module readable while the test file still has access
  to the module's private items via `use super::*;`.
- Cover pure data transforms in `ksd-olcum` (parsing, aggregation, sorting)
  especially. UI rendering is hard to unit-test — keep logic out of draw code
  so it *can* be tested from a sibling test file.
- `cargo test --all-features --locked` must pass before pushing.

## Packaging & release

- `packaging/deb/build.sh` builds the package and checks it; the version is read
  from `Cargo.toml`. There is no release workflow yet.

## Pull requests

- Keep PRs focused and the diff minimal — match the prefix style of recent
  commits (`fix(ui):`, `feat(ui):`, `chore:`).
- Before opening a PR, confirm the full hygiene loop above passes locally.
