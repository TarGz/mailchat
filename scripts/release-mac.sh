#!/bin/bash
# Build Lofimail for Mac on this Mac (Apple silicon and Intel, one universal app), zip it and
# publish it as the GitHub Release v<version>. The apps already installed find it with
# "Check for updates". Same steps as .github/workflows/release.yml, without waiting for a
# GitHub Mac runner. Run it from anywhere, after the version commit is pushed.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version' app/Cargo.toml | cut -d '"' -f2)
JS=$(grep -m1 'const VERSION' version.js | cut -d '"' -f2)
[ "$JS" = "$VERSION" ] || { echo "version.js says $JS, Cargo.toml says $VERSION" >&2; exit 1; }
git fetch -q origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || { echo "Push main first: the release points at the pushed commit" >&2; exit 1; }

echo "==> Lofimail $VERSION"
(cd app && cargo build --release --target aarch64-apple-darwin && cargo build --release --target x86_64-apple-darwin)

OUT=$(mktemp -d)
APP="$OUT/Lofimail.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create -output "$APP/Contents/MacOS/Lofimail" \
  app/target/aarch64-apple-darwin/release/mailchat \
  app/target/x86_64-apple-darwin/release/mailchat
cp app/assets/MailChat.icns "$APP/Contents/Resources/MailChat.icns"
# The light/dark icon needs Xcode's actool; without it the .icns (dark) is the icon.
if xcrun --find actool >/dev/null 2>&1; then
  ICONOUT=$(mktemp -d)
  xcrun actool app/assets/AppIcon.icon --compile "$ICONOUT" --platform macosx \
    --minimum-deployment-target 11.0 --app-icon AppIcon --output-partial-info-plist "$ICONOUT/partial.plist" >/dev/null
  cp "$ICONOUT/Assets.car" "$APP/Contents/Resources/Assets.car"
  [ -f "$ICONOUT/AppIcon.icns" ] && cp "$ICONOUT/AppIcon.icns" "$APP/Contents/Resources/MailChat.icns"
else
  echo "==> No Xcode here: the icon stays dark" >&2
fi
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Lofimail</string>
  <key>CFBundleDisplayName</key><string>Lofimail</string>
  <key>CFBundleExecutable</key><string>Lofimail</string>
  <key>CFBundleIconFile</key><string>MailChat</string>
  <key>CFBundleIconName</key><string>AppIcon</string>
  <key>CFBundleIdentifier</key><string>org.terraz.mailchat</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppleEventsUsageDescription</key><string>Lofimail adds the mail you choose to Reminders.</string>
</dict>
</plist>
PLIST
# Ad-hoc seal (not a Developer ID signature): Apple silicon refuses to run a bundle without one.
codesign --force --deep --sign - "$APP"
ZIP="$OUT/Lofimail-${VERSION}-macos-universal.zip"
ditto -c -k --keepParent "$APP" "$ZIP"

gh release create "v$VERSION" "$ZIP" --target "$(git rev-parse HEAD)" --title "v$VERSION" --notes "Lofimail $VERSION for Mac (Apple silicon and Intel).

**First launch:** this build isn't signed with an Apple Developer ID, so macOS blocks it the first time.
1. Unzip, move **Lofimail.app** to Applications.
2. Right-click (or Control-click) Lofimail.app → **Open** → **Open**.
3. If macOS only offers *Done* / *Move to Trash*: open **System Settings → Privacy & Security**, scroll down to the message about Lofimail and click **Open Anyway**.

After that it opens normally. Settings are shared between your Macs through iCloud Drive (MailChat/settings.json)."
echo "==> Released v$VERSION"
