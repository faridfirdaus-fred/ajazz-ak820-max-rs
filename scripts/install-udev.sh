#!/bin/sh
# Install the hidraw permission rules. Run with: sudo ./scripts/install-udev.sh
set -eu
if [ "$(id -u)" -ne 0 ]; then
    echo "run as root: sudo $0" >&2
    exit 1
fi
DIR=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
install -m 0644 "$DIR/udev/99-ajazz-ak820-max.rules" /etc/udev/rules.d/99-ajazz-ak820-max.rules
udevadm control --reload-rules
udevadm trigger --subsystem-match=hidraw
echo "Installed /etc/udev/rules.d/99-ajazz-ak820-max.rules"
echo "Unplug/replug the keyboard (or re-login) to refresh ACLs."
