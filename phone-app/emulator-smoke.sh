#!/usr/bin/env bash
# Opens the phone app on an Android emulator and fails if it crashes. Run by the "Phone app (Android)" workflow
# inside the emulator runner, with the x86_64 debug APK already built. Prints the crash (and the app's own log lines)
# into the job log, and keeps the whole log in logcat.txt.
set -uo pipefail
apk=$(find phone-app/src-tauri/gen/android/app/build/outputs/apk -name '*.apk' | head -n 1)
pkg=app.meetesh.phone
[ -n "$apk" ] || { echo "no APK found"; exit 1; }
adb install -r -g "$apk" || exit 1
# -g granted every permission; take the microphone back so the first open is like a fresh install.
adb shell pm revoke "$pkg" android.permission.RECORD_AUDIO || true

fail=0
check() { # $1 = what this open is
  adb logcat -c
  adb shell monkey -p "$pkg" -c android.intent.category.LAUNCHER 1 >/dev/null
  sleep 25
  adb logcat -d > "logcat-$1.txt"
  echo "=== $1: the app's own lines and any crash ==="
  grep -E "Meetesh|AndroidRuntime|FATAL|DEBUG +:|$pkg|ForegroundService|tauri|RustStdout" "logcat-$1.txt" | grep -v -E 'glBindAttrib|Access denied finding' | head -n 200
  echo "=== $1: services ==="
  adb shell dumpsys activity services "$pkg" | head -n 30
  if adb shell pidof "$pkg" >/dev/null; then
    echo "=== $1: still running after 25 s ==="
  else
    echo "=== $1: NOT RUNNING (crashed or closed) ==="
    fail=1
  fi
  adb exec-out screencap -p > "screen-$1.png" || true
  adb shell am force-stop "$pkg"
}

check first-open-no-mic
adb shell pm grant "$pkg" android.permission.RECORD_AUDIO
check open-with-mic
# Paired before (a made-up laptop at the host's address, which does not answer): the app starts a session and opens
# the microphone by itself at start, as on a phone that was paired once. The file goes where the app keeps it.
echo '{"addr":"10.0.2.2:47890","fingerprint":"cd34","name":"Phone","key":"","secret":"ab12"}' > /tmp/laptop.json
adb push /tmp/laptop.json /data/local/tmp/laptop.json
# (adb shell joins its arguments into one command line, so the inner command is quoted as one string.)
adb shell "cat /data/local/tmp/laptop.json | run-as $pkg sh -c 'cat > laptop.json'"
echo "planted: $(adb shell "run-as $pkg cat laptop.json")"
check paired-mic-opens
cat logcat-*.txt > logcat.txt
exit $fail
