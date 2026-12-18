#!/bin/bash
# Build the iPhone/iPad app on the Mac Studio and send it to TestFlight.
# Run from the MacBook Pro:  ./scripts/ios-testflight.sh
# It pulls main on the Mac Studio, archives with Xcode, signs with the App Store Connect key in
# ~/.appstoreconnect/private_keys/ there, and uploads. The signing certificate stays in the Mac
# Studio's build keychain (lofimail-build), so no new certificate is made at each build.
set -euo pipefail
HOST=targz@targzs-Mac-Studio-3.local
KEY_ID=395B54VGCM
ISSUER=00e76b1a-1dc9-409c-be47-f52be062e623
TEAM=NQ6T2243BD
# Each upload needs a higher build number than the last one: the GitHub run count, plus one.
BUILD=$(( $(gh run list --repo TarGz/mailchat --workflow ios.yml -L 1 --json number -q '.[0].number') + 1 ))
echo "==> Build $BUILD"
ssh -o BatchMode=yes "$HOST" "BUILD=$BUILD KEY_ID=$KEY_ID ISSUER=$ISSUER TEAM=$TEAM bash -s" <<'REMOTE'
set -euo pipefail
export PATH=/opt/homebrew/bin:$PATH
KEY=~/.appstoreconnect/private_keys/AuthKey_$KEY_ID.p8
test -f "$KEY" || { echo "No key at $KEY" >&2; exit 1; }
# The build keychain holds the one Apple Development certificate; its password is in a file
# only this account can read, so no one has to type anything.
security unlock-keychain -p "$(cat ~/.appstoreconnect/build-keychain-pw)" ~/Library/Keychains/lofimail-build.keychain-db
cd ~/Documents/GIT/_RustApp/Lofimail
git pull -q
git log -1 --format="==> %h %s"
cd ios
xcodegen -q
rm -rf build/MailChat.xcarchive build/export
AUTH="-allowProvisioningUpdates -authenticationKeyPath $KEY -authenticationKeyID $KEY_ID -authenticationKeyIssuerID $ISSUER"
xcodebuild -project MailChat.xcodeproj -scheme MailChat -configuration Release \
  -destination 'generic/platform=iOS' -archivePath build/MailChat.xcarchive \
  CURRENT_PROJECT_VERSION=$BUILD $AUTH archive > build/archive.log 2>&1 || { grep -E "error:" build/archive.log | head -20; exit 1; }
echo "==> Archived"
cat > build/export.plist <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>method</key><string>app-store-connect</string>
  <key>destination</key><string>upload</string>
  <key>teamID</key><string>$TEAM</string>
  <key>signingStyle</key><string>automatic</string>
</dict></plist>
PLIST
xcodebuild -exportArchive -archivePath build/MailChat.xcarchive -exportOptionsPlist build/export.plist \
  -exportPath build/export $AUTH > build/export.log 2>&1 || { grep -E "error" build/export.log | head -20; exit 1; }
echo "==> Uploaded to TestFlight"
REMOTE
