#!/bin/sh
# Adds KITT System Doctor to this user's applications menu; `kur.sh kaldir`
# removes it. The entry runs the release build in this checkout, so a new
# build needs no new installation. Nothing starts on its own.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ksd=$(cd "$here/../.." && pwd)/target/release/ksd
data=${XDG_DATA_HOME:-$HOME/.local/share}
entry=$data/applications/kitt-system-doctor.desktop
icon=$data/icons/hicolor/scalable/apps/kitt-system-doctor.svg
if [ "${1:-}" = kaldir ]; then
    rm -f "$entry" "$icon"
    exit
fi
# A personal entry hides the one from the package, so the menu would keep
# opening this build after every package upgrade.
if [ -e "${KSD_PAKET_KAYDI:-/usr/share/applications/kitt-system-doctor.desktop}" ]; then
    echo "DURDU: paket kurulu; menü kaydını o sağlar. Kişisel kayıt onu gizler." >&2
    exit 1
fi
[ -x "$ksd" ] || { echo "Önce derleyin: cargo build --release --locked" >&2; exit 1; }
mkdir -p "${entry%/*}" "${icon%/*}"
cp "$here/kitt-system-doctor.svg" "$icon"
sed "s|@KSD@|\"$ksd\"|" "$here/kitt-system-doctor.desktop" > "$entry"
