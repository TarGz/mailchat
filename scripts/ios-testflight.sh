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
# Each upload needs a higher build number than the last one on TestFlight: ask Apple, plus one.
LAST=$(ssh -o BatchMode=yes "$HOST" "KEY_ID=$KEY_ID ISSUER=$ISSUER /opt/homebrew/bin/node --input-type=module" <<'JS'
import crypto from "crypto"; import fs from "fs"; import os from "os";
const kid=process.env.KEY_ID, iss=process.env.ISSUER;
const key=fs.readFileSync(os.homedir()+"/.appstoreconnect/private_keys/AuthKey_"+kid+".p8");
const b=o=>Buffer.from(JSON.stringify(o)).toString("base64url"); const now=Math.floor(Date.now()/1000);
const head=b({alg:"ES256",kid,typ:"JWT"})+"."+b({iss,iat:now,exp:now+600,aud:"appstoreconnect-v1"});
const tok=head+"."+crypto.sign("sha256",Buffer.from(head),{key,dsaEncoding:"ieee-p1363"}).toString("base64url");
const r=await fetch("https://api.appstoreconnect.apple.com/v1/builds?filter[app]=6848699092&sort=-version&limit=1",{headers:{Authorization:"Bearer "+tok}});
console.log((await r.json()).data[0].attributes.version);
JS
)
BUILD=$(( LAST + 1 ))
# The version people see (0.34.0): the project's, from version.js, same as the Mac app.
VERSION=$(sed -nE 's/^const VERSION = ["'"'"']([0-9.]+)["'"'"'].*/\1/p' version.js)
echo "==> Build $BUILD"
ssh -o BatchMode=yes "$HOST" "BUILD=$BUILD VERSION=$VERSION KEY_ID=$KEY_ID ISSUER=$ISSUER TEAM=$TEAM bash -s" <<'REMOTE'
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
  CURRENT_PROJECT_VERSION=$BUILD MARKETING_VERSION=$VERSION $AUTH archive > build/archive.log 2>&1 || { grep -E "error:" build/archive.log | head -20; exit 1; }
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
