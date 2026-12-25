package app.pocketop.phone

import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings

/** What holds the app back in the background, as far as an app can know it. */
internal object Held {
  /**
   * `restricted` when the person has forbidden it, which Android says. `late` when the readings for
   * the widgets come much too late without a reason that Android gives. Otherwise null.
   *
   * Its bucket and the reason why a job waits say nothing here: with a widget the app is always in the
   * best bucket, and while the page that asks is open, nothing holds a job back.
   */
  fun by(context: Context): String? = when {
    isRestricted(context) -> "restricted"
    isSaving(context) -> null
    Prefs(context).late >= Turns.LATE && Reading.plan(context).every > 0 -> "late"
    else -> null
  }

  private fun isRestricted(context: Context) = Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
    context.getSystemService(ActivityManager::class.java).isBackgroundRestricted

  fun isSaving(context: Context): Boolean {
    val power = context.getSystemService(PowerManager::class.java)
    return power.isPowerSaveMode && !power.isIgnoringBatteryOptimizations(context.packageName)
  }

  /** There it stands under "Battery", also on a Samsung. */
  fun openAppSettings(context: Context) = context.startActivity(
    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
      .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
  )
}
