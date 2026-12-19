#!/usr/bin/env bash
# Run after `tauri android init` (the Android project is generated, not kept in the repository). It adds what the phone
# app needs and the generator does not: permission to use the microphone, asked for when the app opens.
set -euo pipefail
cd "$(dirname "$0")/src-tauri/gen/android/app/src/main"

manifest=AndroidManifest.xml
if ! grep -q 'android.permission.RECORD_AUDIO' "$manifest"; then
  sed -i 's|<uses-permission android:name="android.permission.INTERNET" />|&\n    <uses-permission android:name="android.permission.RECORD_AUDIO" />|' "$manifest"
  grep -q 'android.permission.RECORD_AUDIO' "$manifest" || sed -i '0,/<application/s|<application|<uses-permission android:name="android.permission.RECORD_AUDIO" />\n    <application|' "$manifest"
fi
grep -q 'android.permission.RECORD_AUDIO' "$manifest" || { echo "could not add the microphone permission to $manifest"; exit 1; }

activity=$(find . -name MainActivity.kt | head -n 1)
[ -n "$activity" ] || { echo "MainActivity.kt not found"; exit 1; }
if ! grep -q 'RECORD_AUDIO' "$activity"; then
  if grep -q 'super.onCreate(savedInstanceState)' "$activity"; then
    sed -i 's|super.onCreate(savedInstanceState)|&\n    if (checkSelfPermission(android.Manifest.permission.RECORD_AUDIO) != android.content.pm.PackageManager.PERMISSION_GRANTED) {\n      requestPermissions(arrayOf(android.Manifest.permission.RECORD_AUDIO), 1)\n    }|' "$activity"
  else
    echo "MainActivity.kt has no onCreate to extend; the microphone permission will not be asked for"; exit 1
  fi
fi
echo "patched $manifest and $activity"
