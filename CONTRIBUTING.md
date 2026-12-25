# Contributing

[Türkçe](CONTRIBUTING.tr.md)

Issues and changes go to the project page,
<https://github.com/bodrumonline/kitt-system-doctor>. It is not open yet. This is
what will help.

## Reports from other hardware

The most useful contribution. The program was developed on one AMD machine; see
[what is verified](docs/en/HARDWARE.md). Please say:

1. version (`ksd-cli --version`), distribution, desktop, kernel (`uname -r`);
2. graphics card and driver, kind of disks, laptop or desktop;
3. what the page shows and what another tool shows at the same moment;
4. a screenshot or the output of `ksd-cli summary`.

Reports can contain program names and addresses. Read them before you post.

## Code

- Rust, edition 2024. Libraries: see [install](docs/en/INSTALL.md#build-from-source).
- The rules the code follows are in [CLAUDE.md](CLAUDE.md): never show an
  unmeasured value as zero, never wake a sleeping graphics card, never change
  anything without the approval window, no daemon and no telemetry.
- All visible text exists in English and Turkish. If you know only one, say so.
- Every diagnosis rule needs a case that triggers it and a look-alike that must
  not. Use invented names and documentation addresses (`192.0.2.0/24`) in tests.
- Do not copy from GPL projects; this program is MIT.
- Keep changes small and talk about large ones first.

Before you send a change:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-features --locked
```

`cargo test -- --ignored` additionally starts and stops two services of its own
in your user session.

After a change of dependencies run `scripts/third_party.py` and commit the
result.

## How changes get in

Development happens in one repository and is exported to the public one after
tests and a privacy check. An accepted change is applied there under your name
and appears here with the next export, which names you in its message. So it
can take a moment until you see it, and the commit number will differ.

By contributing you agree that your change is published under the
[MIT License](LICENSE).

## Conduct

Be polite, stay with the subject, assume good intent. Harassment is not
tolerated.
