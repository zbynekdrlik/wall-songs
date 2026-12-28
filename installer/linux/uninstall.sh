#!/usr/bin/env bash
# Takes wall-songs out of this computer: sudo /opt/wall-songs/app/current/uninstall.sh
# The songs, the configuration and the logs in /var/lib/wall-songs stay.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=installer/linux/common.sh
. "$here/common.sh"
[ "$(id -u)" = 0 ] || { echo "it has to be root: sudo $0" >&2; exit 1; }
stop
pkill -x wall-songs-tray || true # there may be no icon
for service in "${services[@]}"; do rm -f "$units/$service.service"; done
systemctl daemon-reload
rm -f "$icon"
rm -rf /opt/wall-songs
say "removed; $root stays"
