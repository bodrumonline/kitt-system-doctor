# Install and remove

[Türkçe](../tr/KURULUM.md) · [Documents](../README.md)

## Requirements

- 64-bit PC (x86-64), Linux with systemd, glibc 2.34 or newer.
- A desktop with Wayland or X11. Without one `ksd-cli` still works.
- About 33 MB on disk. While open the window used 15–40 MB of memory on the
  test machine.

| System | Package | State |
|---|---|---|
| Ubuntu 26.04 | DEB | installed, used and removed in a clean virtual machine |
| Kali Linux (rolling, based on Debian testing) | DEB | same, with an X11 desktop (XFCE), and on a real computer, started from a USB stick |
| Ubuntu 24.04 | DEB | started with the libraries of 24.04, not installed on it |
| Ubuntu 22.04, Debian 12 and 13, Linux Mint 22, Pop!_OS | DEB | should work by its requirements, **not tried** |
| Fedora, openSUSE, Arch | none yet | build from source, **not tried** |

## Debian, Ubuntu and related systems

Download the package and its `.sha256` file from the
[release page](https://github.com/bodrumonline/kitt-system-doctor/releases/tag/v0.9.0-beta.1)
into the same folder. The package is not signed.

```sh
sha256sum -c kitt-system-doctor_0.9.0-beta.1_amd64.deb.sha256
sudo apt install ./kitt-system-doctor_0.9.0-beta.1_amd64.deb
```

The `./` matters: it tells `apt` to take the file. Then open **KITT System
Doctor** from the applications menu, or run `ksd`.

The package adds two programs (`ksd`, `ksd-cli`), a menu entry, an icon and
documents. It starts no service, adds no timer and no startup entry and changes
no setting. The file of the optional black box is included but switched off.

### Optional programs

| Program | Adds |
|---|---|
| `udisks2` | disk health |
| `upower` | batteries of wireless devices |
| `iproute2` | details of connections |
| `curl` | speed test |
| `bpftrace` and `pkexec` | UDP/QUIC traffic by program |

`apt` installs the first three together with the package, unless you turned
recommended packages off.

## Update

Install the newer package the same way; settings stay. The program does not look
for updates by itself.

## Remove

```sh
sudo apt remove kitt-system-doctor
```

Close the window first. If you use the black box, choose **Stop** and turn off
**Start by itself** on the Crash Analysis page before that, or run
`ksd-cli black-box stop` and `ksd-cli black-box disable`.

What remains are your settings and a small cache in your home directory, and, if
you used these parts, the recordings of the black box, saved setups and the list
of changes that can be undone. To remove them too:

```sh
rm -r ~/.config/kitt-system-doctor ~/.cache/kitt-system-doctor ~/.local/state/kitt-system-doctor
```

Reports you saved stay where you put them.

## Build from source

Needs Rust with edition 2024 and, by their Debian names, `libfontconfig1-dev`,
`libxkbcommon-dev`, `libx11-dev`, `libxcb1-dev`, `libwayland-dev`.

```sh
cargo build --release --locked
target/release/ksd        # window
target/release/ksd-cli    # command line
```

`packaging/kullanici/kur.sh` adds this build to the applications menu of your
user, `kur.sh kaldir` removes it. If you later install the package, remove this
entry first: it takes precedence. While the package is installed, `kur.sh` adds
no entry. If you removed it afterwards, log out and in once: the GNOME menu can
keep the old entry in memory for the whole session.

To make the package yourself: `packaging/deb/build.sh`. It needs `dpkg-deb`,
`cc` and Noto Sans (`fonts-noto-core`), works without network access once the
crates are fetched (`cargo fetch --locked`), and writes to `target/deb/`.

## If something goes wrong

| What you see | Reason and remedy |
|---|---|
| `apt` cannot find the file | write `./` in front of the name |
| `GLIBC_2.34 not found` | the system is too old |
| `ksd` ends with a message about the display | it was started without a desktop, for example over SSH; use `ksd-cli` |
| Text or window too small | Settings, Interface scale |
| Disk health "could not be read" | install `udisks2`; many USB boxes do not pass the question on |
