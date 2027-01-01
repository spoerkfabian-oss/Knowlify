#!/usr/bin/env bash
# Installs the tablet app (built with -PemulatorAbi=x86_64) on the running simulated tablet and runs its
# device tests. Fails if one of them does.
set -euo pipefail
cd "$(dirname "$0")/../android/app/build/outputs/apk"
app=io.github.spoerkfabian.knowlify.pentest

# The screen of a Galaxy Tab S6 Lite.
adb shell wm size 1200x2000
adb shell wm density 240
# Too slow for its own work beside the tests.
for package in com.google.android.gms com.android.vending; do
  adb shell pm disable-user "$package" >/dev/null 2>&1 || true
done
adb install -r debug/app-debug.apk
adb install -r androidTest/debug/app-debug-androidTest.apk
adb logcat -c
result="$(adb shell am instrument -w "$app.test/androidx.test.runner.AndroidJUnitRunner")"
echo "$result"
# The command itself succeeds even if a test failed.
if ! grep -q '^OK (' <<<"$result"; then
  adb logcat -d -b crash | tail -40
  exit 1
fi
