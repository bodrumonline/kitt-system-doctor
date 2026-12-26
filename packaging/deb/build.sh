#!/bin/bash
# Builds a .deb for Debian, Ubuntu and what is based on them, from this
# checkout and without network access. Needs dpkg-deb, cc and Noto Sans.
#   packaging/deb/build.sh [output directory]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); root=$(cd "$here/../.." && pwd)
out=$(realpath -m "${1:-$root/target/deb}")
font=${KSD_FONT:-/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf}
ofl=$here/OFL-1.1.txt
[ -f "$font" ] || { echo "font not found: $font (fonts-noto-core)" >&2; exit 1; }
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
version=${version/-/\~} # so that apt sorts a beta before its release
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT; tree=$work/tree
umask 022

# Newer names than this would shut out Debian 12 and Ubuntu 22.04.
newest=2.34
cc -O2 -fno-builtin -c "$here/old-glibc.c" -o "$work/old-glibc.o"
printf '#include <math.h>\nint main(int c, char **v) { float x = c; return !(acosf(x) == 0 && hypotf(3 * x, 4 * x) == 5 && atan2f(0 * x, x) == 0); }\n' > "$work/try.c"
cc -O1 -fno-builtin "$work/try.c" "$work/old-glibc.o" -lm -o "$work/try"
timeout 5 "$work/try" || { echo "old-glibc.c does not work with this compiler" >&2; exit 1; }

# The programs must not carry the folders of whoever built them.
cargo_home=${CARGO_HOME:-$HOME/.cargo}
target=$(realpath -m "${CARGO_TARGET_DIR:-$root/target/package}")
export RUSTFLAGS="-D warnings --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$root=/ksd --remap-path-prefix=$target=/ksd/target -C link-arg=$work/old-glibc.o"
export SLINT_DEFAULT_FONT=$font CARGO_TARGET_DIR=$target
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git -C "$root" log -1 --format=%ct)}
(cd "$root" && cargo build --release --locked --offline -p ksd-arayuz -p ksd-cli)

doc=$tree/usr/share/doc/kitt-system-doctor
install -D -m755 -t "$tree/usr/bin" "$CARGO_TARGET_DIR/release/ksd" "$CARGO_TARGET_DIR/release/ksd-cli"
install -D -m644 "$root/packaging/kullanici/kitt-system-doctor.svg" "$tree/usr/share/icons/hicolor/scalable/apps/kitt-system-doctor.svg"
install -D -m644 -t "$tree/usr/lib/systemd/user" "$root/packaging/systemd/ksd-black-box.service"
install -d "$tree/usr/share/applications" "$doc" "$tree/DEBIAN"
sed 's|@KSD@|ksd|' "$root/packaging/kullanici/kitt-system-doctor.desktop" > "$tree/usr/share/applications/kitt-system-doctor.desktop"
indent() { sed 's/^\s*$/./; s/^/ /' "$1"; }
while IFS= read -r line; do
    case $line in
        @MIT@) indent <(tail -n +5 "$root/LICENSE") ;;
        @OFL@) indent "$ofl" ;;
        *) printf '%s\n' "$line" ;;
    esac
done < "$here/copyright" > "$doc/copyright"
gzip -9n < "$root/THIRD-PARTY-LICENSES.txt" > "$doc/THIRD-PARTY-LICENSES.txt.gz"
printf 'kitt-system-doctor (%s) unstable; urgency=medium\n\n  * Beta release, see CHANGELOG.md in the source.\n\n -- Gökhan Arslan <221538825+bodrumonline@users.noreply.github.com>  %s\n' \
    "$version" "$(date -u -R -d "@$SOURCE_DATE_EPOCH")" | gzip -9n > "$doc/changelog.gz"

for program in "$tree"/usr/bin/*; do
    if strings "$program" | grep -E '/home/|/root/' | grep -v '^/home/me' | head -3 | grep .; then
        echo "$program names a folder of the build machine" >&2; exit 1
    fi
    # Weak names may be missing at run time.
    late=$(objdump -T "$program" | awk '$2 != "w" && /GLIBC_/' | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1)
    [ "$(printf 'GLIBC_%s\n%s\n' $newest "$late" | sort -V | tail -1)" = "GLIBC_$newest" ] ||
        { echo "$program needs $late, newer than $newest" >&2; exit 1; }
done

size=$(du -sk --apparent-size "$tree/usr" | cut -f1)
sed "s/@VERSION@/$version/; s/@SIZE@/$size/" "$here/control" > "$tree/DEBIAN/control"
(cd "$tree" && find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums)
find "$tree" -exec touch -hd "@$SOURCE_DATE_EPOCH" {} +
mkdir -p "$out"
dpkg-deb --root-owner-group -Zxz --build "$tree" "$out/kitt-system-doctor_${version/\~/-}_amd64.deb" # GitHub renames files with a tilde
