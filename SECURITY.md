# Security policy

[Türkçe](SECURITY.tr.md)

## Supported versions

| Version | Security fixes |
|---|---|
| 0.9.0-beta | yes |
| 0.8.0-beta | no, please update |
| 0.7.0-beta | no, please update |
| 0.6.0-beta | no, please update |
| older test builds | no |

## Reporting a problem

Use **Security → Report a vulnerability** on the project page,
<https://github.com/bodrumonline/kitt-system-doctor>. Only the maintainer sees
such a report. Please do not put the details of a vulnerability into a public
issue.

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
- A repair plan (`.ksdrepair`) that does something the Repair Center did not show,
  runs a step nobody selected, or hits another target than the one displayed.
- A way to gain rights through the administrator counter (`pkexec bpftrace`).
- Data leaving the computer without the user starting it.
- A folder, address or name of the build machine inside a package.

Not a vulnerability: what the program shows is limited to what your user may
read; anyone who can use your session can see the same.

## How it is built to be safe

- The window never runs as root; the package starts no service and installs no
  `setuid` file and no polkit rule. The optional black box is a service of the user,
  off by default, without rights to the network.
- Every change goes through one approval window that shows the exact command.
- Processes are identified by number and start time, so a reused number is not
  hit by mistake.
- Repair plans are refused as a whole if anything in them is unknown. They can only
  name actions of a fixed list, no commands, and the program judges the risk itself.
- The program contacts no AI service. A plan written by an assistant is treated like
  any file from a stranger: checked on this computer, shown, and run only step by
  step after your approval.
- The support page can open one fixed HTTPS address of PayPal and nothing else. The
  program has no payment code and no keys.
- The package is **not signed** in this beta. Compare the SHA-256 sum published
  with it.
