package app.pocketop.phone

import android.Manifest
import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.PersistableBundle
import android.provider.Settings
import android.view.HapticFeedbackConstants
import android.view.WindowManager
import app.pocketop.phone.widgets.WidgetSettings
import app.pocketop.phone.widgets.Widgets
import expo.modules.kotlin.Promise
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

/** The interface for JavaScript. The types and their meaning are in index.ts of this module. */
class PocketopPhoneModule : Module() {
  private val context: Context
    get() = requireNotNull(appContext.reactContext).applicationContext

  private var unfollow: (() -> Unit)? = null

  @SuppressLint("InlinedApi") // Asks for the permission only where it exists.
  override fun definition() = ModuleDefinition {
    Name("PocketopPhone")

    Events("onFold", "onIgnored", "onLock", "onNetwork", "onUpdate")

    OnCreate {
      current = this@PocketopPhoneModule
      Messages.createChannels(context)
      unfollow = Tailnet.follow(context) { say("onNetwork") }
    }

    OnDestroy {
      unfollow?.invoke()
      if (current === this@PocketopPhoneModule) current = null
    }

    Function("setReading") { tells: Boolean, hasMachines: Boolean, minutes: Int ->
      val prefs = Prefs(context)
      val every = minutes * 60_000L
      val isNew = prefs.tells != tells || prefs.hasMachines != hasMachines || prefs.every != every
      if (prefs.every != every) {
        prefs.late = 0
        prefs.gap = 0
      }
      prefs.tells = tells
      prefs.hasMachines = hasMachines
      prefs.every = every
      // The JavaScript that a turn has just started says the same as before. The turn goes on.
      if (isNew || !Reading.turn.isLocked) Reading.follow(context)
    }

    Function("appLeft") { hasValues: Boolean, hasAlerts: Boolean ->
      val prefs = Prefs(context)
      val now = System.currentTimeMillis()
      if (hasValues) prefs.read = now
      if (hasValues || hasAlerts) {
        prefs.heard = now
        prefs.isOffline = false
      }
      Reading.follow(context)
    }

    Function("background") {
      val prefs = Prefs(context)
      val held = Held.by(context)
      mapOf(
        "saver" to Held.isSaving(context),
        "held" to held,
        "last" to prefs.read.takeIf { it > 0 }?.toDouble(),
        "gap" to prefs.gap.takeIf { it > 0 && held == "late" }?.toDouble(),
      )
    }

    Function("openAppSettings") { Held.openAppSettings(context) }

    Function("openSecuritySettings") {
      context.startActivity(Intent(Settings.ACTION_SECURITY_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    Function("messages") {
      mapOf(
        "allowed" to Messages.areAllowed(context),
        "canAsk" to Messages.canAsk(context),
        "blocked" to Messages.blocked(context),
      )
    }

    AsyncFunction("askForMessages") { promise: Promise ->
      val permissions = appContext.permissions
      if (permissions == null || !Messages.canAsk(context)) {
        promise.resolve(Messages.areAllowed(context))
      } else {
        Prefs(context).asked = true
        permissions.askForPermissions(
          { promise.resolve(Messages.areAllowed(context)) },
          Manifest.permission.POST_NOTIFICATIONS,
        )
      }
    }

    Function("openMessageSettings") { channel: String? ->
      context.startActivity(Messages.settings(context, channel).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    Function("showMessages") { messages: List<Message> ->
      Messages.show(context, messages)
    }

    Function("keepMessages") { keys: List<String> ->
      Messages.keep(context, keys.toSet())
    }

    Function("ignored") {
      Prefs(context).ignored.map { (id, time) -> mapOf("id" to id, "time" to time.toDouble()) }
    }

    Function("forgetIgnored") { ids: List<String> ->
      Prefs(context).forgetIgnored(ids)
    }

    Function("fold") { Fold.now }

    Function("restarted") { Lock.takeTurned() }
    Function("links") { Lock.links }

    Function("canLock") { Lock.isPossible() }

    Function("startLock") { on: Boolean, minutes: Int, hides: Boolean -> Lock.start(on, minutes * 60_000L, hides) }

    Function("isLocked") { Lock.isLocked }

    Function("hidingForbidsScreenshots") { Lock.HIDING_FORBIDS_SCREENSHOTS }

    AsyncFunction("setLock") { on: Boolean, minutes: Int, hides: Boolean ->
      Lock.set(on, minutes * 60_000L, hides, appContext.currentActivity)
    }.runOnQueue(Queues.MAIN)

    AsyncFunction("lockShown") {
      Lock.shown()
    }.runOnQueue(Queues.MAIN)

    AsyncFunction("unlock") { title: String, promise: Promise ->
      Lock.ask(appContext.currentActivity, title) { promise.resolve(it) }
    }.runOnQueue(Queues.MAIN)

    Function("hasTailscale") { Tailnet.isOn(context) }

    Function("openTailscale") { Tailnet.open(context) }

    Function("canInstall") { Updater.canInstall(context) }

    Function("openInstallSettings") { Updater.openInstallSettings(context) }

    Function("update") { version: String -> Updater.start(context, version) }

    Function("updating") { Updater.state() }

    AsyncFunction("confirmUpdate") { Updater.confirm(appContext.currentActivity) }.runOnQueue(Queues.MAIN)

    AsyncFunction("copy") { text: String, hidden: Boolean ->
      val clipboard = context.getSystemService(ClipboardManager::class.java)
      val clip = ClipData.newPlainText("Pocketop", text)
      // Android shows a preview, which this keeps out. The name of the extra counts before Android 13
      // too, only its constant is new.
      if (hidden) {
        clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
      }
      clipboard.setPrimaryClip(clip)
    }.runOnQueue(Queues.MAIN)

    AsyncFunction("tick") {
      val confirm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        HapticFeedbackConstants.CONFIRM
      } else {
        HapticFeedbackConstants.VIRTUAL_KEY
      }
      appContext.currentActivity?.window?.decorView?.performHapticFeedback(confirm)
      Unit
    }.runOnQueue(Queues.MAIN)

    AsyncFunction("keepScreenOn") { on: Boolean ->
      appContext.currentActivity?.window?.run {
        val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
        if (on) addFlags(flag) else clearFlags(flag)
      }
      Unit
    }.runOnQueue(Queues.MAIN)

    AsyncFunction("setWidgets") { text: String ->
      Widgets.write(context, text)
      Prefs(context).isOffline = false
      Widgets.update(context)
    }

    Function("widget") { id: Int ->
      Widgets.kindOf(context, id)?.let { kind ->
        val settings = WidgetSettings(context)[id]
        mapOf(
          "kind" to kind.key,
          "machine" to settings?.machine,
          "shows" to settings?.shows,
          "picked" to settings?.picked.orEmpty(),
        )
      }
    }

    Function("hasWidgets") { Widgets.exist(context) }

    Function("widgetsThere") { Widgets.there(context) }

    Function("widgetKinds") { Widgets.kinds(context) }

    AsyncFunction("saveWidget") { id: Int, machine: String, shows: String, picked: List<String> ->
      if (Widgets.kindOf(context, id) != null) {
        WidgetSettings(context)[id] = WidgetSettings.One(machine, shows, picked)
        Widgets.update(context)
        Reading.follow(context)
        Reading.soon(context)
      }
    }

    AsyncFunction("leave") {
      appContext.currentActivity?.moveTaskToBack(true)
      Unit
    }.runOnQueue(Queues.MAIN)
  }

  internal companion object {
    @SuppressLint("StaticFieldLeak") // Cleared in OnDestroy.
    @Volatile
    private var current: PocketopPhoneModule? = null

    /** Tells JavaScript that something is new, when it runs. */
    fun say(event: String) {
      current?.sendEvent(event)
    }
  }
}
