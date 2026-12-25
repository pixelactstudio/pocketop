package app.pocketop.phone

import android.app.ActivityManager
import android.app.usage.UsageEvents
import android.app.usage.UsageStatsManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.annotation.RequiresApi

/** What holds the app back in the background, as far as Android says it. */
internal object Held {
  private const val RESTRICTED = "restricted"
  private const val SAVER = "saver"
  private const val ASLEEP = "asleep"
  private const val LOOK_BACK_MS = 2 * 86_400_000L

  fun by(context: Context): String? = when {
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && isRestricted(context) -> RESTRICTED
    isSaving(context) -> SAVER
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && wasAsleep(context) -> ASLEEP
    else -> null
  }

  /** The person or the phone has turned off the use of battery in the background. */
  @RequiresApi(Build.VERSION_CODES.P)
  private fun isRestricted(context: Context) =
    context.getSystemService(ActivityManager::class.java).isBackgroundRestricted

  private fun isSaving(context: Context): Boolean {
    val power = context.getSystemService(PowerManager::class.java)
    return power.isPowerSaveMode && !power.isIgnoringBatteryOptimizations(context.packageName)
  }

  /**
   * Android counts the app among those that are hardly used, and gives it few turns. While the app is
   * open it never does, so this looks at the last two days.
   */
  @RequiresApi(Build.VERSION_CODES.P)
  private fun wasAsleep(context: Context): Boolean {
    val now = System.currentTimeMillis()
    val events = context.getSystemService(UsageStatsManager::class.java).queryEventsForSelf(now - LOOK_BACK_MS, now) ?: return false
    val event = UsageEvents.Event()
    while (events.getNextEvent(event)) {
      if (
        event.eventType == UsageEvents.Event.STANDBY_BUCKET_CHANGED &&
        event.appStandbyBucket >= UsageStatsManager.STANDBY_BUCKET_RARE
      ) return true
    }
    return false
  }

  /** The page of the phone that can change it. A Samsung has "Battery" on the page of the app too. */
  fun openSettings(context: Context) {
    val page = if (by(context) == SAVER) {
      Intent(Settings.ACTION_BATTERY_SAVER_SETTINGS)
    } else {
      Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
    }
    try {
      context.startActivity(page.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: ActivityNotFoundException) {
      context.startActivity(Intent(Settings.ACTION_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
  }
}
