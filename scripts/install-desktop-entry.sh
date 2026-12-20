#!/bin/sh
# Install the application-menu shortcut for the current user (no root).
set -eu
DIR=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
GUI="$DIR/target/release/ajazz-ak820-gui"
ICON="$DIR/assets/icon.png"
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
DEST="$APPS/ajazz-ak820-max.desktop"
if [ ! -x "$GUI" ]; then
    echo "Building Rust binaries..."
    (cd "$DIR" && cargo build --release)
fi
mkdir -p "$APPS"
cat > "$DEST" <<DESKTOP
[Desktop Entry]
Type=Application
Version=1.0
Name=AJAZZ AK820 Max
Name[id]=AJAZZ AK820 Max
GenericName=Keyboard RGB Configurator
GenericName[id]=Konfigurasi RGB Keyboard
Comment=Konfigurasi pencahayaan AJAZZ AK820 / 258a:013b (Rust, GTK4)
Comment[en]=Lighting configurator for AJAZZ AK820 / 258a:013b (Rust, GTK4)
Exec=$GUI
Icon=$ICON
Terminal=false
Categories=Settings;HardwareSettings;
Keywords=keyboard;ajazz;ak820;max;rgb;lighting;hidraw;sino;
StartupNotify=true
StartupWMClass=ajazz-ak820-gui
DESKTOP
chmod 0644 "$DEST"
if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$DEST"
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APPS" >/dev/null 2>&1 || true
fi
echo "Installed: $DEST"
