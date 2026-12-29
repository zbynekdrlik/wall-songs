#!/usr/bin/env bash
# Installs a real bundle on a machine that has no wall-songs, checks that it draws and comes back
# after its end, installs over it, breaks a version and removes it. For the CI runner:
#   installer/linux/tests/real-install.sh BUNDLE
set -euo pipefail

bundle=$(realpath "$1")
sample=$(dirname "$0")/../../../assets/sample
root=/var/lib/wall-songs
app=/opt/wall-songs/app
if [ -e /opt/wall-songs ] || [ -e "$root" ]; then echo "wall-songs is installed here" >&2; exit 1; fi
version=$("$bundle/wall-songs" --version)
log=$root/logs/install.log
me=$(id -un)

tell() {
    local file
    for file in "$root"/logs/* "$HOME"/.local/share/wall-songs/logs/*; do
        if [ -e "$file" ]; then echo "--- $file"; cat "$file"; fi
    done
    systemctl --no-pager status 'wall-songs*' || true
}
trap 'tell' ERR

# holds WHAT COMMAND...: the command has to succeed within half a minute.
holds() {
    local what=$1 end=$((SECONDS + 30))
    shift
    until "$@" > /dev/null 2>&1; do
        [ $SECONDS -lt $end ] || { echo "not true: $what" >&2; return 1; }
        sleep 0.5
    done
    echo "ok: $what"
}

# says PATH VALUE: a value of the status, as engine.state.
says() {
    curl -fsS -m 3 http://127.0.0.1:8940/api/status | python3 -c '
import json, sys
value = json.load(sys.stdin)
for key in sys.argv[1].split("."):
    value = value[key]
sys.exit(sys.argv[2] not in str(value))' "$@"
}

state() { curl -fsS -m 10 -X PUT -H 'content-type: application/json' -d "{\"state\":\"$1\"}" http://127.0.0.1:8940/api/state; }

of_user() { [ "$(stat -c %U "$1")" = "$me" ]; }

sudo "$bundle/install.sh"
holds "version $version draws" says version "$version"
holds "the engine draws" says engine.state drawing
holds "without NDI it says so" says output.state unavailable
holds "the version is the current one" test "$(readlink $app/current)" = "$version"
holds "the settings belong to the user of the desktop" of_user "$root/config.toml"
holds "the user cannot change the programs" test ! -w $app/current/wall-songs
holds "nobody else sees the keys" test "$(stat -c %a "$root/tls")" = 700
holds "without [sound] the state says so" says sound.state unset
for service in wall-songs wall-songs-ears wall-songs-switch; do
    holds "$service starts with the computer" systemctl is-enabled "$service"
    holds "$service does not run as root" test "$(ps -o user:32= -p "$(systemctl show -p MainPID --value $service)" | tr -d ' ')" = "$me"
done

# The notes of Ableton come over ALSA, and only the group audio may read them. The port that is in
# every computer gives back what is sent to it: the song in deck 6, and half a second later its
# first phrase.
cp "$sample/song.toml" "$root/songs/900.toml"
cp "$sample/decks.toml" "$root"
printf '\n[midi]\nport = "Midi Through"\n' >> "$root/config.toml"
state off
state on
holds "the port of the notes is open" says midi.state open
notes=$(mktemp --suffix .mid)
printf 'MThd\0\0\0\6\0\0\0\1\0\140MTrk\0\0\0\14\0\233\4\144\140\235\0\144\0\377\57\0' > "$notes"
sudo aplaymidi --port "Midi Through" "$notes"
holds "a note starts its song" says engine.song 900
holds "and the next one its phrase" says engine.showing "Narodil sa Kristus Pán"

printf '\n[wall]\n[sound]\ndevice = "test"\ninterface = "no such card"\n' >> "$root/config.toml"
holds "the ears take the configuration over and tell the service" says sound.state waiting

sudo systemctl kill --signal KILL wall-songs wall-songs-ears wall-songs-switch
holds "the service comes back" says engine.state drawing
holds "and the ears" says sound.state waiting
holds "and the switch, which says that there is no NDI here" says wall.error NDI

# The icon needs a desktop. This one has a screen, and nobody has to see it.
XDG_RUNTIME_DIR=$(mktemp -d) timeout 60 xvfb-run -a "$app/current/wall-songs-tray" &
holds "the icon says how wall-songs is" grep -rq "the icon says .*wall-songs v$version" "$HOME/.local/share/wall-songs/logs"
holds "and opens the page after the logon" grep -rq 'opened page="http://127.0.0.1:8940/live"' "$HOME/.local/share/wall-songs/logs"
holds "it is started by every logon" grep -qx "Exec=$app/current/wall-songs-tray" /etc/xdg/autostart/wall-songs-tray.desktop

state off
sudo "$bundle/install.sh"
holds "an update leaves it off" says state off
state on
holds "it can be turned on" says engine.state drawing
holds "one engine runs" test "$(pgrep -cx wall-songs)" = 1
holds "the wall was left before" grep -rq 'somebody is about to end this program' "$root/logs"

# A version that says who it is and does nothing else.
broken=$(mktemp -d)
cp -r "$bundle/." "$broken"
# shellcheck disable=SC2016 # it is a script
printf '#!/bin/sh\n[ "$1" = --version ] && echo 999.0.0\n' > "$broken/wall-songs"
if sudo "$broken/install.sh" --wait 5; then echo "not true: a broken version is refused" >&2; false; fi
holds "the version before runs again" says version "$version"
holds "and draws" says engine.state drawing
holds "it is the current one" test "$(readlink $app/current)" = "$version"
holds "the log says why" grep -q '999.0.0 does not work after 5 s' "$log"

sudo "$app/current/uninstall.sh"
holds "nothing runs any more" sh -c '! pgrep -f "[/]opt/wall-songs/"'
holds "no unit is left" sh -c '! ls /etc/systemd/system | grep wall-songs'
holds "the songs and the configuration stay" test -e "$root/config.toml"
