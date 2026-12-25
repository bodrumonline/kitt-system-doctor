# Security policy

[Türkçe](SECURITY.tr.md)

## Supported versions

| Version | Security fixes |
|---|---|
| 0.6.0-beta | yes |
| older test builds | no |

## Reporting a problem

Use **Security → Report a vulnerability** on the project page,
<https://github.com/bodrumonline/kitt-system-doctor>. Only the maintainer sees
such a report. Please do not put the details of a vulnerability into a public
issue.

The project page is not open yet; this way works from the day it opens.

Useful in a report: version (`ksd-cli --version`), distribution, what you did,
what happened, what an attacker would gain. Remove names and addresses you do
not want to share.

This is a project of one person. No answer time is promised. Reports are
credited in the changelog if the reporter wishes.

## What counts

- A way to make the program run a command or signal a process without approval,
  or a different one from what the approval window shows.
- A name of a process, service, device or remote host that makes the program do
  something instead of being displayed.
- A way to gain rights through the administrator counter (`pkexec bpftrace`).
- Data leaving the computer without the user starting it.
- A folder, address or name of the build machine inside a package.

Not a vulnerability: what the program shows is limited to what your user may
read; anyone who can use your session can see the same.

## How it is built to be safe

- The window never runs as root; the package installs no service, no `setuid`
  file and no polkit rule.
- Every change goes through one approval window that shows the exact command.
- Processes are identified by number and start time, so a reused number is not
  hit by mistake.
- The package is **not signed** in this beta. Compare the SHA-256 sum published
  with it.
