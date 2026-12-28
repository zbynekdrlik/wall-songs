# What install.sh and uninstall.sh both need.
# shellcheck shell=bash disable=SC2034 # they use it

app=/opt/wall-songs/app
ears=/opt/wall-songs/ears
root=/var/lib/wall-songs
units=/etc/systemd/system
icon=/etc/xdg/autostart/wall-songs-tray.desktop
services=(wall-songs wall-songs-ears wall-songs-switch)

say() {
    printf '%(%Y-%m-%dT%H:%M:%S)T %s\n' -1 "$1" | tee -a "$root/logs/install.log"
}

# Of the service. The port is a key of the first, nameless part of config.toml.
address() {
    local port
    port=$(sed -n '/^[[:space:]]*\[/q; s/^[[:space:]]*port[[:space:]]*=[[:space:]]*\([0-9]\+\).*/\1/p' "$root/config.toml")
    echo "http://127.0.0.1:${port:-8940}"
}

# Before all of them stop, the wall gets the other source, which stays there without the switch.
stop() {
    if systemctl is-active --quiet wall-songs; then
        curl -fsS -m 3 -X POST -o /dev/null "$(address)/api/wall/leave" || say "nobody left the wall"
    fi
    local service
    for service in "${services[@]}"; do
        if [ -e "$units/$service.service" ]; then systemctl disable --quiet --now "$service"; fi
    done
}
