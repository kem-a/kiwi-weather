#!/bin/bash
#
# Build AppImage for Kiwi Weather using appimagetool
#
# Quick local build from an existing release build. It uses the host's
# GTK4/libadwaita at runtime; use make-anyimage.sh for a portable build.
#
# Usage: ./scripts/make-appimage.sh
#
# Requirements:
#   - Compiled build: run `cargo build --release` first
#   - gettext (msgfmt), for the translations
#   - appimagetool (will be downloaded if not found)
#   - desktop-file-utils (optional, for validation)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"

# App info
APP_NAME="KiwiWeather"
APP_ID="com.github.KiwiWeather"
BINARY_NAME="kiwi-weather"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$PROJECT_DIR/Cargo.toml" | head -1)
ARCH=$(uname -m)

# Output
PACKAGE_DIR="$PROJECT_DIR"
APPIMAGE_NAME="$APP_NAME-${VERSION}-${ARCH}.AppImage"

echo "=== Building AppImage for $APP_NAME v$VERSION ==="
echo "Output: $PACKAGE_DIR/$APPIMAGE_NAME"

# Verify build exists
TARGET_DIR="${CARGO_TARGET_DIR:-$PROJECT_DIR/target}"
if [ ! -f "$TARGET_DIR/release/$BINARY_NAME" ]; then
    echo "Error: Binary not found at $TARGET_DIR/release/$BINARY_NAME"
    echo "Please run 'cargo build --release' first."
    exit 1
fi

# Check/download appimagetool
APPIMAGETOOL=""
if command -v appimagetool &>/dev/null; then
    APPIMAGETOOL="appimagetool"
elif [ -f "$PROJECT_DIR/appimagetool" ]; then
    APPIMAGETOOL="$PROJECT_DIR/appimagetool"
else
    echo "Downloading appimagetool..."
    curl -Lo "$PROJECT_DIR/appimagetool" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"
    chmod +x "$PROJECT_DIR/appimagetool"
    APPIMAGETOOL="$PROJECT_DIR/appimagetool"
fi

APPDIR=$(mktemp -d)
trap "rm -rf '$APPDIR'" EXIT
# mktemp creates 0700 dirs; appimagetool requires the AppDir to be world-readable
chmod 755 "$APPDIR"

echo "Creating AppDir structure..."

install -Dm755 "$TARGET_DIR/release/$BINARY_NAME" "$APPDIR/usr/bin/$BINARY_NAME"
install -Dm644 "$PROJECT_DIR/data/$APP_ID.desktop" "$APPDIR/usr/share/applications/$APP_ID.desktop"
install -Dm644 "$PROJECT_DIR/data/$APP_ID.metainfo.xml" "$APPDIR/usr/share/metainfo/$APP_ID.metainfo.xml"
install -Dm644 "$PROJECT_DIR/data/icons/hicolor/scalable/apps/$APP_ID.svg" \
    "$APPDIR/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg"
install -Dm644 "$PROJECT_DIR/data/icons/hicolor/symbolic/apps/$APP_ID-symbolic.svg" \
    "$APPDIR/usr/share/icons/hicolor/symbolic/apps/$APP_ID-symbolic.svg"
for icon in kiwi-weather-qrcode-symbolic kiwi-weather-github-symbolic; do
    install -Dm644 "$PROJECT_DIR/data/icons/hicolor/scalable/actions/$icon.svg" \
        "$APPDIR/usr/share/icons/hicolor/scalable/actions/$icon.svg"
done
# Translations, next to the binary where src/i18n.rs looks first
while IFS= read -r lang; do
    case "$lang" in \#*|"") continue ;; esac
    [ -f "$PROJECT_DIR/po/$lang.po" ] || continue
    mkdir -p "$APPDIR/usr/share/locale/$lang/LC_MESSAGES"
    msgfmt -o "$APPDIR/usr/share/locale/$lang/LC_MESSAGES/kiwi-weather.mo" "$PROJECT_DIR/po/$lang.po"
done < "$PROJECT_DIR/po/LINGUAS"

# AppRun: expose the bundled icons to the icon theme. No LD_LIBRARY_PATH,
# the host's GTK4/libadwaita are used.
cat > "$APPDIR/AppRun" << 'EOF'
#!/bin/bash
HERE="$(dirname "$(readlink -f "$0")")"
export XDG_DATA_DIRS="$HERE/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
exec "$HERE/usr/bin/kiwi-weather" "$@"
EOF
chmod +x "$APPDIR/AppRun"

# Desktop file and icon at AppDir root
install -Dm644 "$APPDIR/usr/share/applications/$APP_ID.desktop" "$APPDIR/$APP_ID.desktop"
install -Dm644 "$APPDIR/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg" "$APPDIR/$APP_ID.svg"
ln -sf "$APP_ID.svg" "$APPDIR/.DirIcon"

# Validate desktop file
if command -v desktop-file-validate &>/dev/null; then
    desktop-file-validate "$APPDIR/$APP_ID.desktop" || true
fi

# Build AppImage
echo "Creating AppImage..."

# Releases ship only the AnyLinux build, so local builds update to it
UPDATE_INFO="gh-releases-zsync|kem-a|kiwi-weather|latest|*anylinux*${ARCH}.AppImage.zsync"
echo "Update information: $UPDATE_INFO"

# appimagetool also writes the .zsync file when update info is set
ARCH=$ARCH "$APPIMAGETOOL" --updateinformation "$UPDATE_INFO" "$APPDIR" "$PACKAGE_DIR/$APPIMAGE_NAME"

SIZE=$(du -h "$PACKAGE_DIR/$APPIMAGE_NAME" | cut -f1)

echo ""
echo "=== AppImage created successfully ==="
echo "Output: $PACKAGE_DIR/$APPIMAGE_NAME"
echo "Size: $SIZE"
echo ""
echo "To run: ./$APPIMAGE_NAME"
