#!/bin/sh
# Build an installable Debian package with a Plasma application-menu entry.
set -eu
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
ARCH=amd64
NAME="bandtime_${VERSION}_${ARCH}"

if [ ! -x target/release/bandtime ] || [ ! -x target/release/bandtime-setclock ]; then
  cargo build --release
fi
strip -s target/release/bandtime target/release/bandtime-setclock 2>/dev/null || true

STAGE=$(mktemp -d)
cleanup() { rm -rf "$STAGE"; }
trap cleanup EXIT

mkdir -p \
  "$STAGE/usr/bin" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/metainfo" \
  "$STAGE/usr/share/icons/hicolor/48x48/apps" \
  "$STAGE/usr/share/icons/hicolor/64x64/apps" \
  "$STAGE/usr/share/icons/hicolor/128x128/apps" \
  "$STAGE/usr/share/icons/hicolor/256x256/apps" \
  "$STAGE/usr/share/polkit-1/actions" \
  "$STAGE/usr/share/polkit-1/rules.d" \
  "$STAGE/DEBIAN"

install -m 0755 target/release/bandtime "$STAGE/usr/bin/bandtime"
install -m 0755 target/release/bandtime-setclock "$STAGE/usr/bin/bandtime-setclock"
install -m 0644 packaging/bandtime.desktop "$STAGE/usr/share/applications/bandtime.desktop"
install -m 0644 packaging/net.bandtime.metainfo.xml "$STAGE/usr/share/metainfo/net.bandtime.BandTime.metainfo.xml"
install -m 0644 assets/bandtime-48.png "$STAGE/usr/share/icons/hicolor/48x48/apps/bandtime.png"
install -m 0644 assets/bandtime-64.png "$STAGE/usr/share/icons/hicolor/64x64/apps/bandtime.png"
install -m 0644 assets/bandtime-128.png "$STAGE/usr/share/icons/hicolor/128x128/apps/bandtime.png"
install -m 0644 assets/bandtime-256.png "$STAGE/usr/share/icons/hicolor/256x256/apps/bandtime.png"
install -m 0644 packaging/net.bandtime.policy "$STAGE/usr/share/polkit-1/actions/net.bandtime.policy"
install -m 0644 packaging/50-bandtime.rules "$STAGE/usr/share/polkit-1/rules.d/50-bandtime.rules"

# Checksums Discover and apt expect. Paths are relative to the package root.
(cd "$STAGE" && find usr -type f -print0 | sort -z | xargs -0 md5sum) > "$STAGE/DEBIAN/md5sums"
chmod 0644 "$STAGE/DEBIAN/md5sums"

cat > "$STAGE/DEBIAN/control" <<EOF
Package: bandtime
Version: ${VERSION}
Section: hamradio
Priority: optional
Architecture: ${ARCH}
Depends: libc6 (>= 2.34)
Recommends: polkit, xwayland, libx11-6, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, libxcb-xkb1, libxrandr2, libxrender1, libxfixes3
Maintainer: G3BAM <g3bam@localhost>
Description: FT8 clock companion for WSJT-X
 Author: G3BAM.
 Listens to the WSJT-X UDP reporting port, shows decoded messages,
 averages the DT time-error column, and can step the system clock
 to a selected station or to the band average.
 On open it can set the clock from an atomic time server, then turn
 the computer's automatic time back on when the window closes.
 It can also repeat those messages to any number of other programs,
 each on its own port, and pass their answers back to WSJT-X.
 A Plasma / KDE application menu entry is installed.
EOF

cat > "$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "configure" ] || [ "$1" = "abort-upgrade" ]; then
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
  fi
  # Do not reload polkit here. Discover is still inside a polkit transaction,
  # and restarting it aborts the install with a generic "update issue".
  # Polkit notices new policy files on its own.
  if command -v timeout >/dev/null 2>&1; then
    if command -v kbuildsycoca6 >/dev/null 2>&1; then
      timeout 20 kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
    elif command -v kbuildsycoca5 >/dev/null 2>&1; then
      timeout 20 kbuildsycoca5 --noincremental >/dev/null 2>&1 || true
    fi
  fi
fi
exit 0
EOF
chmod 0755 "$STAGE/DEBIAN/postinst"

cat > "$STAGE/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "remove" ] || [ "$1" = "purge" ]; then
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
  fi
fi
exit 0
EOF
chmod 0755 "$STAGE/DEBIAN/postrm"

OUT="packaging/${NAME}.deb"
rm -f "$OUT"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT" >/dev/null
echo "$OUT"
