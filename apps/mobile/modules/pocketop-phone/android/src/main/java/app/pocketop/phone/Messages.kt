package app.pocketop.phone

import android.Manifest
import android.app.KeyguardManager
import android.app.Notification
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.util.Log
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import android.app.NotificationManager
import android.content.pm.PackageManager
import app.pocketop.phone.widgets.Widgets
import expo.modules.kotlin.records.Field
import expo.modules.kotlin.records.Record

/** One message. The words come from src/lib/messages.ts, and are only ever shown as text. */
internal class Message : Record {
  @Field val id: String = ""
  @Field val kind: String = ""
  @Field val channel: String = ""
  @Field val title: String = ""
  @Field val text: String = ""
  @Field val time: Double = 0.0
  @Field val link: String = ""
}

internal object Messages {
  /** All have the same number and differ in their tag, which is the `id` of the message. */
  private const val NUMBER = 1
  private const val KIND = "pocketop.kind"

  /** The one about an update of the app has no tag. */
  private const val UPDATE_NUMBER = 2
  private const val UPDATE = "update"
  private const val FIRING = "firing"

  private class Channel(val id: String, val name: String, val importance: Int)

  private val channels = listOf(
    Channel("critical", "Critical alerts", NotificationManagerCompat.IMPORTANCE_HIGH),
    Channel("warning", "Warnings", NotificationManagerCompat.IMPORTANCE_DEFAULT),
    Channel("ended", "Alerts that have ended", NotificationManagerCompat.IMPORTANCE_LOW),
  )

  fun createChannels(context: Context) = NotificationManagerCompat.from(context).createNotificationChannelsCompat(
    channels.map { NotificationChannelCompat.Builder(it.id, it.importance).setName(it.name).build() }
  )

  fun areAllowed(context: Context): Boolean = NotificationManagerCompat.from(context).areNotificationsEnabled()

  /** Android asks the person only since version 13. Before that, messages are allowed from the start. */
  fun canAsk(context: Context): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
    !Prefs(context).asked && !isPermitted(context)

  private fun isPermitted(context: Context): Boolean = Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
    ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

  /** The channels for alerts that the person has turned off in Android. */
  fun blocked(context: Context): List<String> = NotificationManagerCompat.from(context).notificationChannelsCompat
    .filter { it.importance == NotificationManagerCompat.IMPORTANCE_NONE && it.id != UPDATE }
    .map { it.id }

  /** The page of Android for the messages of this app, or for one channel. */
  fun settings(context: Context, channel: String?): Intent = when {
    Build.VERSION.SDK_INT < Build.VERSION_CODES.O ->
      Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
    channel == null -> Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
    else -> Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_CHANNEL_ID, channel)
  }.putExtra("android.provider.extra.APP_PACKAGE", context.packageName)

  fun show(context: Context, messages: List<Message>) {
    if (!isPermitted(context)) return
    val manager = NotificationManagerCompat.from(context)
    for (message in messages) {
      try {
        @Suppress("MissingPermission") // Lint does not see through isPermitted.
        manager.notify(message.id, NUMBER, build(context, message))
      } catch (error: RuntimeException) {
        // Such as one that is too large for Android. The others are shown all the same.
        Log.w("Pocketop", "message", error)
      }
    }
  }

  private fun build(context: Context, message: Message): Notification {
    fun base() = NotificationCompat.Builder(context, message.channel)
      .setSmallIcon(R.drawable.pocketop_sign)
      .setColor(ContextCompat.getColor(context, R.color.pocketop_accent))
      .setCategory(NotificationCompat.CATEGORY_ERROR)
      .setWhen(message.time.toLong())
      .setShowWhen(true)
      // Only counts before Android 8, which has the channels.
      .setPriority(if (message.channel == "critical") NotificationCompat.PRIORITY_HIGH else NotificationCompat.PRIORITY_DEFAULT)

    return base()
      .setContentTitle(message.title)
      .setContentText(message.text)
      .setContentIntent(Links.open(context, message.link))
      .setAutoCancel(true)
      // On the lock screen of a phone that hides sensitive content, the other one stands there.
      .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
      .setPublicVersion(
        base().setContentTitle(if (message.kind == FIRING) "An alert" else "An alert has ended").build()
      )
      .addExtras(Bundle().apply { putString(KIND, message.kind) })
      .apply { if (message.kind == FIRING) addAction(ignoreAction(context, message)) }
      .build()
  }

  private fun ignoreAction(context: Context, message: Message): NotificationCompat.Action {
    // The id is in the address, because intents that only differ in their extras count as one.
    val intent = Intent(context, IgnoreReceiver::class.java)
      .setData(Uri.fromParts("pocketop-ignore", message.id, null))
      .putExtra(IgnoreReceiver.LINK, message.link)
    val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
    return NotificationCompat.Action.Builder(0, "Ignore for a day", PendingIntent.getBroadcast(context, 0, intent, flags))
      // Nobody else silences an alert on a locked phone. Before Android 12, IgnoreReceiver sees to it.
      .setAuthenticationRequired(true)
      .build()
  }

  fun hide(context: Context, id: String) = NotificationManagerCompat.from(context).cancel(id, NUMBER)

  /**
   * About an update of the app itself, in place of the one before. The words are here, because
   * JavaScript does not run right after an installation. [percent] is null when nothing is under way,
   * and below zero when nobody knows how far it is.
   */
  fun showUpdate(context: Context, title: String, text: String?, percent: Int? = null) {
    if (!isPermitted(context)) return
    val manager = NotificationManagerCompat.from(context)
    // Without a sound. JavaScript, which makes the other channels, may not have run yet.
    manager.createNotificationChannel(
      NotificationChannelCompat.Builder(UPDATE, NotificationManagerCompat.IMPORTANCE_LOW).setName("Updates of the app").build()
    )
    val builder = NotificationCompat.Builder(context, UPDATE)
      .setSmallIcon(R.drawable.pocketop_sign)
      .setColor(ContextCompat.getColor(context, R.color.pocketop_accent))
      .setPriority(NotificationCompat.PRIORITY_LOW)
      .setContentTitle(title)
      .setContentText(text)
      .setContentIntent(Links.open(context, "pocketop:///settings/update"))
      .setAutoCancel(percent == null)
      .setOnlyAlertOnce(true)
    if (percent != null) {
      builder.setCategory(NotificationCompat.CATEGORY_PROGRESS)
        .setProgress(100, maxOf(percent, 0), percent < 0)
        // Goes away by itself when Android ends the app, and nothing says any more how far it is.
        .setTimeoutAfter(60_000)
    }
    try {
      @Suppress("MissingPermission") // Lint does not see through isPermitted.
      manager.notify(UPDATE_NUMBER, builder.build())
    } catch (error: RuntimeException) {
      Log.w("Pocketop", "message", error)
    }
  }

  fun hideUpdate(context: Context) = NotificationManagerCompat.from(context).cancel(UPDATE_NUMBER)

  /** Takes away all but these. A key is the kind and the id, as `messageKey` in messages.ts writes it. */
  fun keep(context: Context, keys: Set<String>) {
    // Android lists its own message for a group of ours too. That one has another number.
    context.getSystemService(NotificationManager::class.java).activeNotifications
      .filter { it.id == NUMBER && it.tag != null }
      .filter { "${it.notification.extras.getString(KIND)} ${it.tag}" !in keys }
      .forEach { hide(context, it.tag) }
  }
}

/**
 * "Ignore for a day", without the app. The notifications belong to JavaScript, so this only notes
 * it. JavaScript takes it over at once when it runs, otherwise at its next start.
 */
class IgnoreReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val id = intent.data?.schemeSpecificPart ?: return
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S && isLocked(context)) {
      // The alert opens instead, behind the lock of the phone.
      intent.getStringExtra(LINK)?.let { context.startActivity(Links.intent(context, it)) }
      return
    }
    Prefs(context).ignore(id, System.currentTimeMillis())
    Messages.hide(context, id)
    Widgets.updateAfter(context, goAsync())
    PocketopPhoneModule.say("onIgnored")
  }

  private fun isLocked(context: Context) = context.getSystemService(KeyguardManager::class.java).isDeviceLocked

  internal companion object {
    const val LINK = "pocketop.link"
  }
}

internal object Links {
  /** Opens a page of the app, whose links are in src/lib/links.ts. */
  fun intent(context: Context, link: String): Intent = Intent(Intent.ACTION_VIEW, Uri.parse(link))
    // Never another app, also when the activity is not found.
    .setPackage(context.packageName)
    .setComponent(context.packageManager.getLaunchIntentForPackage(context.packageName)?.component)
    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

  fun open(context: Context, link: String): PendingIntent = PendingIntent.getActivity(
    context,
    0,
    intent(context, link),
    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
  )
}
