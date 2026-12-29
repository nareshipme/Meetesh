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
# --- Keep listening with the screen off or another app in front: a foreground service of type "microphone" (Android
# stops the microphone of an app that is not visible unless such a service runs, and shows its notification).
for perm in FOREGROUND_SERVICE FOREGROUND_SERVICE_MICROPHONE POST_NOTIFICATIONS; do
  if ! grep -q "android.permission.$perm" "$manifest"; then
    sed -i "0,/<application/s|<application|<uses-permission android:name=\"android.permission.$perm\" />\n    <application|" "$manifest"
  fi
done
if ! grep -q 'ListeningService' "$manifest"; then
  sed -i '0,/<\/application>/s|</application>|    <service android:name=".ListeningService" android:exported="false" android:foregroundServiceType="microphone" />\n    </application>|' "$manifest"
fi
grep -q 'ListeningService' "$manifest" || { echo "could not register the listening service in $manifest"; exit 1; }

pkg=$(grep -m1 '^package ' "$activity" | awk '{print $2}')
cat > "$(dirname "$activity")/ListeningService.kt" <<KT
package $pkg

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder

/** Keeps the app (and so its microphone) alive while the screen is off or another app is in front. */
class ListeningService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val channelId = "listening"
    val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    val builder = if (Build.VERSION.SDK_INT >= 26) {
      manager.createNotificationChannel(NotificationChannel(channelId, "Listening", NotificationManager.IMPORTANCE_LOW))
      Notification.Builder(this, channelId)
    } else {
      @Suppress("DEPRECATION") Notification.Builder(this)
    }
    val note = builder
      .setContentTitle("Meetesh is running")
      .setContentText("Open the app to see whether it is listening or paused.")
      .setSmallIcon(android.R.drawable.ic_btn_speak_now)
      .setOngoing(true)
      .build()
    if (Build.VERSION.SDK_INT >= 29) startForeground(1, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE) else startForeground(1, note)
    return START_STICKY
  }

  companion object {
    /** Start it once the microphone permission is granted (Android refuses a microphone service before that). */
    fun start(context: Context) {
      if (context.checkSelfPermission(android.Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) return
      try {
        val intent = Intent(context, ListeningService::class.java)
        if (Build.VERSION.SDK_INT >= 26) context.startForegroundService(intent) else context.startService(intent)
      } catch (e: Exception) {
        android.util.Log.w("Meetesh", "could not start the listening service: " + e)
      }
    }
  }
}
KT

if ! grep -q 'ListeningService' "$activity"; then
  sed -i 's|super.onCreate(savedInstanceState)|&\n    ListeningService.start(this)|' "$activity"
  # After the person answers the permission question, start it then.
  if ! grep -q 'onRequestPermissionsResult' "$activity"; then
    sed -i '$ d' "$activity"
    cat >> "$activity" <<KT

  override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
    super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    ListeningService.start(this)
  }
}
KT
  fi
fi
grep -q 'ListeningService.start' "$activity" || { echo "could not start the listening service from $activity"; exit 1; }
# The generated activity draws the app under Android's status bar (edge to edge), and the page does not leave room for it:
# the top of the screen was hidden behind the clock and icons. Keep the app below the status bar.
sed -i '/enableEdgeToEdge()/d; /import androidx.activity.enableEdgeToEdge/d' "$activity"
echo "patched $manifest and $activity"
