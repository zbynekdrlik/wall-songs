#!/usr/bin/env bash
# Installs wall-songs on Linux, or a newer version of it, and waits until it draws. When it does
# not, the version before is started again.
#
#   sudo ./install.sh [--user NAME] [--wait SECONDS]
#
# Run it from the unpacked bundle. To go back to the version before, run the one in
# /opt/wall-songs/app/<version>. The services run for NAME, the user of the desktop: without it for
# the one they run for already, and the first time for the one who calls sudo.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=installer/linux/common.sh
. "$here/common.sh"

user=$(systemctl show --property User --value wall-songs)
user=${user:-${SUDO_USER:-}}
wait_s=60
while [ $# -gt 0 ]; do
    case $1 in
        --user) user=${2:?a name}; shift 2 ;;
        --wait) wait_s=${2:?seconds}; shift 2 ;;
        *) sed -n '2,9s/^# \{0,1\}//p' "${BASH_SOURCE[0]}" >&2; exit 2 ;;
    esac
done
[ "$(id -u)" = 0 ] || { echo "it has to be root: sudo $0" >&2; exit 1; }
case $user in '' | root) echo "say for whom, with --user" >&2; exit 1 ;; esac
own() { install -d -o "$user" -g "$(id -gn "$user")" "$@"; }

# Every version has a folder of its own, so the one before stays whole for a way back.
copy() {
    # Going back installs from there; then there is nothing to copy.
    [ "$here" != "$app/$version" ] || return 0
    rm -rf "${app:?}/$version"
    cp -r "$here" "$app/$version"
    chown -R root:root "$app/$version"
}

# Points everything at one version, and starts it.
start() {
    ln -sfn "$1" "$app/current"
    # At one path in every version, as on Windows, where the Dante network lets programs in by it.
    install -d "$ears"
    install -m 755 "$app/$1/wall-songs-ears" "$ears/"
    for service in "${services[@]}"; do
        sed "s/@USER@/$user/" "$app/$1/$service.service" > "$units/$service.service"
    done
    install -d "$(dirname "$icon")"
    install -m 644 "$app/$1/wall-songs-tray.desktop" "$icon"
    systemctl daemon-reload
    systemctl enable --quiet --now "${services[@]}"
}

# Whether the service answers with this version, has heard from the switch of the wall, draws and
# knows whether the ears run; while it is off it does not draw or listen. Else it says what is
# missing.
works() {
    local status
    status=$(curl -fsS -m 3 "$(address)/api/status") || return 1
    python3 -c '
import json, sys
status = json.load(sys.stdin)
wall, sound, engine = status["wall"], status["sound"], status["engine"]
waits = []
if status["version"] != sys.argv[1]:
    waits.append("version " + status["version"])
if wall and not (wall["shows"] or wall["error"] or wall["direct"] or wall["resolume"] is False):
    waits.append("no word of the switch")
if status["state"] != "off":
    if engine["state"] != "drawing":
        waits.append("engine " + engine["state"] + " " + (engine["error"] or ""))
    if sound["state"] == "starting":
        waits.append("no word of the ears")
if waits:
    sys.exit(", ".join(waits))
if status["state"] == "off":
    sys.exit(print("is off, as it was before"))
print("draws on", engine["adapter"])
print("NDI:", status["output"]["state"], (status["output"]["error"] or "").split(" (")[0])
print("sound:", sound["state"], sound["error"] or "")
' "$1" <<< "$status"
}

wait_for() {
    local end=$((SECONDS + wait_s)) told
    until told=$(works "$1" 2>&1); do
        if [ $SECONDS -ge $end ]; then
            say "$1 does not work after $wait_s s: $told"
            return 1
        fi
        sleep 0.5
    done
    say "$1 $told"
}

# All but this version and the one to go back to: the one before, or the newest other one when the
# same version was installed again.
prune() {
    local old others=()
    for old in "$app"/*/; do
        old=$(basename "$old")
        case $old in current | "$version") ;; *) others+=("$old") ;; esac
    done
    [ ${#others[@]} -gt 1 ] || return 0
    if [ "$before" = "$version" ]; then
        before=$(printf '%s\n' "${others[@]}" | sort -V | tail -1)
    fi
    for old in "${others[@]}"; do
        if [ "$old" != "$before" ]; then
            rm -rf "${app:?}/$old"
            say "removed the old version $old"
        fi
    done
}

# Whatever went wrong, something runs in the end.
back() {
    [ -z "$done" ] || return 0
    say "the installation of $version failed"
    if [ -n "$before" ] && [ -x "$app/$before/wall-songs" ]; then
        say "going back to $before"
        stop
        start "$before"
        [ "$before" = "$version" ] || rm -rf "${app:?}/$version"
    fi
}

version=$("$here/wall-songs" --version)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "no version: $version" >&2; exit 1; }
before=$(readlink "$app/current" || true)
own "$root" "$root"/{logs,songs,themes,fonts}
# The certificate with its key, and the keys of others. Nobody else looks in there.
own -m 700 "$root/tls"
say "installing $version for $user, before it: '$before'"
if [ ! -e "$root/config.toml" ]; then
    install -o "$user" -g "$(id -gn "$user")" -m 644 "$here/config.default.toml" "$root/config.toml"
fi
# The graphics card and the notes of Ableton (ALSA), also when nobody has logged on.
for group in video render audio; do
    if getent group "$group" > /dev/null; then usermod --append --groups "$group" "$user"; fi
done
[ -e /usr/lib/ndi/libndi.so.6 ] || say "there is no NDI in /usr/lib/ndi (https://ndi.video): nothing will be sent"

done=
trap back EXIT
stop
install -d "$app"
copy
start "$version"
wait_for "$version"
done=yes
prune
