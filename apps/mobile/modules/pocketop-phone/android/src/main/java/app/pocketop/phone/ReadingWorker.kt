package app.pocketop.phone

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
import android.os.SystemClock
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import app.pocketop.phone.widgets.Widgets
import com.facebook.react.ReactApplication
import com.facebook.react.ReactHost
import com.facebook.react.ReactInstanceEventListener
import com.facebook.react.bridge.Arguments
import com.facebook.react.bridge.ReactContext
import com.facebook.react.common.LifecycleState
import com.facebook.react.jstasks.HeadlessJsTaskConfig
import com.facebook.react.jstasks.HeadlessJsTaskContext
import com.facebook.react.jstasks.HeadlessJsTaskEventListener
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Reading all machines in the background, as [Plan] says. Android can hold back each way to that, so
 * there are three: the work that comes again and again, the alarm with which Android wakes the widgets
 * every half hour, and a tap on the time of a widget.
 */
internal object Reading {
  private const val PERIODIC = "reading"
  private const val NOW = "reading now"
  private const val ASKED = "reading asked"

  /** After a tap, values that are only this old are new enough. */
  const val JUST_READ_MS = 20_000L

  /** Only one at a time, whoever wanted it. */
  val turn = Mutex()

  fun plan(context: Context): Plan {
    val prefs = Prefs(context)
    return Plan(
      alerts = prefs.hasMachines && prefs.tells && Messages.areAllowed(context),
      every = if (prefs.hasMachines && Widgets.exist(context)) prefs.every else 0,
    )
  }

  /** Starts, moves or ends the work, after something has changed that it depends on. */
  fun follow(context: Context) {
    val prefs = Prefs(context)
    val plan = plan(context)
    val now = System.currentTimeMillis()
    prefs.awaited = Turns.next(prefs.read, plan.every, now)
    val work = WorkManager.getInstance(context)
    if (plan.period == 0L) {
      work.cancelUniqueWork(PERIODIC)
      return
    }
    val request = PeriodicWorkRequestBuilder<ReadingWorker>(plan.period, TimeUnit.MILLISECONDS)
      .setConstraints(anyNetwork())
      .setNextScheduleTimeOverride(plan.next(prefs.read, prefs.heard, now))
      .build()
    work.enqueueUniquePeriodicWork(PERIODIC, ExistingPeriodicWorkPolicy.UPDATE, request)
  }

  /** Once more, for a widget that was just set up. By then the app has left the screen. */
  fun soon(context: Context) {
    val request = OneTimeWorkRequestBuilder<ReadingWorker>()
      .setConstraints(anyNetwork())
      .setInputData(workDataOf(ReadingWorker.ONCE to true, ReadingWorker.IS_NEW to true))
      .setInitialDelay(3, TimeUnit.SECONDS)
      .build()
    WorkManager.getInstance(context).enqueueUniqueWork(NOW, ExistingWorkPolicy.REPLACE, request)
  }

  /** Android has woken the widgets. Another way to a turn, for a phone that holds back the work. */
  fun ifDue(context: Context) {
    val prefs = Prefs(context)
    if (Held.isSaving(context)) prefs.savedAt = System.currentTimeMillis()
    val plan = plan(context)
    val now = System.currentTimeMillis()
    if (plan.readsValues(prefs.read, now) || plan.asksForAlerts(prefs.heard, now)) atOnce(context, NOW)
  }

  /** The app is on the screen again. A reading that has not come until now counts as late. */
  fun opened(context: Context) {
    val prefs = Prefs(context)
    val every = plan(context).every
    val now = System.currentTimeMillis()
    if (every == 0L || now - prefs.awaited <= every) return
    noteLate(context, prefs, every, hasCome = false)
    prefs.awaited = now + every
  }

  fun noteLate(context: Context, prefs: Prefs, every: Long, hasCome: Boolean) {
    val wasSaving = Held.isSaving(context) || prefs.savedAt >= prefs.awaited
    val now = System.currentTimeMillis()
    val before = prefs.late
    prefs.late = Turns.late(before, prefs.awaited, every, now, wasSaving, hasCome)
    if (prefs.late == 0) prefs.gap = 0 else if (prefs.late > before) prefs.gap = maxOf(prefs.gap, Turns.gap(prefs.read, now))
  }

  /** A tap on the time of the widget `id`. Another one does nothing until the reading is over. */
  fun touch(context: Context, id: Int) {
    val prefs = Prefs(context)
    val now = System.currentTimeMillis()
    if (!prefs.hasMachines || id in prefs.touched(now)) return
    if (!hasAnyNetwork(context)) {
      prefs.isOffline = true
      return
    }
    prefs.touch(id, now)
    atOnce(context, ASKED)
    // Whatever becomes of the work, the widget does not say "Reading" for ever.
    alarms(context).set(AlarmManager.ELAPSED_REALTIME, SystemClock.elapsedRealtime() + Prefs.TOUCH_MS + 1000, forget(context))
  }

  /** The reading is over, or after more than a minute nothing has come of it. */
  fun forgetTouches(context: Context, isInVain: Boolean) {
    val prefs = Prefs(context)
    if (!prefs.hasTouches) return
    prefs.forgetTouches()
    if (isInVain) prefs.isOffline = true else alarms(context).cancel(forget(context))
  }

  private fun alarms(context: Context) = context.getSystemService(AlarmManager::class.java)

  private fun forget(context: Context) = PendingIntent.getBroadcast(
    context,
    0,
    Intent(context, ReadAgainReceiver::class.java).setAction(ReadAgainReceiver.FORGET),
    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
  )

  private fun atOnce(context: Context, name: String) {
    val request = OneTimeWorkRequestBuilder<ReadingWorker>()
      .setConstraints(anyNetwork())
      .setInputData(workDataOf(ReadingWorker.ONCE to true))
    // Such a work also runs, and has the network, while the battery saver holds back all others. An
    // older Android would need a service in the foreground for it.
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      request.setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
    }
    WorkManager.getInstance(context).enqueueUniqueWork(name, ExistingWorkPolicy.KEEP, request.build())
  }

  /**
   * WorkManager's own "connected" means the internet, but machines at home can be reached while that
   * is down, and others only through a VPN. There has to be a condition: only for a work that asks for
   * a network does Android open it while the app is idle. Before Android 9 there is none.
   */
  private fun anyNetwork(): Constraints {
    val network = NetworkRequest.Builder().removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN).build()
    return Constraints.Builder().setRequiredNetworkRequest(network, NetworkType.NOT_REQUIRED).build()
  }

  private fun connectivity(context: Context) = context.getSystemService(ConnectivityManager::class.java)

  /** Android opens the network for the app a moment after the work has begun. */
  suspend fun hasNetwork(context: Context): Boolean = withTimeoutOrNull(NETWORK_MS) {
    while (connectivity(context).activeNetwork == null) delay(250)
    true
  } ?: false

  private const val NETWORK_MS = 5_000L

  /** Also counts one that Android does not let the app use at this moment. */
  @Suppress("DEPRECATION")
  private fun hasAnyNetwork(context: Context): Boolean = connectivity(context).run {
    allNetworks.any { getNetworkCapabilities(it)?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_RESTRICTED) == true }
  }

  /**
   * Changes when the phone joins another network. The active one alone stays the same below a VPN.
   */
  @Suppress("DEPRECATION")
  fun networks(context: Context): String =
    connectivity(context).allNetworks.map { it.networkHandle }.sorted().joinToString()
}

/** A tap on the time of a widget, and the alarm that ends its "Reading" when nothing has come. */
class ReadAgainReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val app = context.applicationContext
    if (intent.action == FORGET) {
      Reading.forgetTouches(app, isInVain = !Reading.turn.isLocked)
    } else {
      Reading.touch(app, intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID))
    }
    Widgets.updateAfter(app, goAsync())
  }

  internal companion object {
    const val FORGET = "app.pocketop.phone.FORGET"

    fun tap(context: Context, id: Int): PendingIntent = PendingIntent.getBroadcast(
      context,
      // Intents that only differ in their extras count as one, but not those with another number.
      id,
      Intent(context, ReadAgainReceiver::class.java).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id),
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
  }
}

/**
 * Runs the headless task of src/background.ts. It does so itself and not through the service of
 * React Native, because Android does not let an app start a service from the background.
 */
class ReadingWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
  /** Always a success: trying again before the next turn would only cost battery. */
  override suspend fun doWork(): Result {
    if (Prefs(applicationContext).hasMachines) Reading.turn.withLock { takeTurn() }
    // The next turn is one after this one.
    if (inputData.getBoolean(ONCE, false)) Reading.follow(applicationContext)
    return Result.success()
  }

  private suspend fun takeTurn() {
    val context = applicationContext
    val prefs = Prefs(context)
    val plan = Reading.plan(context)
    val now = System.currentTimeMillis()
    val isAsked = prefs.touched(now).isNotEmpty()
    val isNew = inputData.getBoolean(IS_NEW, false)
    // Another work can have read meanwhile.
    val readsValues = when {
      isAsked -> Turns.isDue(prefs.read, Reading.JUST_READ_MS, now)
      isNew -> true
      else -> plan.readsValues(prefs.read, now)
    }
    var isInVain = isAsked
    try {
      if (!readsValues && !plan.asksForAlerts(prefs.heard, now)) {
        isInVain = false
      } else if (Reading.hasNetwork(context)) {
        val isOpen = (context as ReactApplication).reactHost?.lifecycleState == LifecycleState.RESUMED
        if (readsValues && !isAsked && !isNew && !isOpen) Reading.noteLate(context, prefs, plan.every, hasCome = true)
        isInVain = !read(context, prefs, plan, readsValues, isAsked)
      }
    } finally {
      // Also when Android ends the work before its time.
      if (isAsked || readsValues) {
        Reading.forgetTouches(context, isInVain)
        Widgets.update(context)
      }
    }
  }

  /** False when nothing has come of it. A machine that does not answer says so in the data of the widgets. */
  private suspend fun read(context: Context, prefs: Prefs, plan: Plan, readsValues: Boolean, isAsked: Boolean): Boolean {
    // Also ends a JavaScript that hangs. Android would allow 10 minutes.
    val hasRead = withTimeoutOrNull(PATIENCE_MS) {
      withContext(Dispatchers.Main) { read((context as ReactApplication).reactHost!!, readsValues, isAsked) }
    }
    // The app is open, and its connections do it.
    if (hasRead == false) return true
    // Also when no machine has answered: the next attempt is the next turn.
    prefs.heard = System.currentTimeMillis()
    if (readsValues) {
      prefs.read = prefs.heard
      prefs.awaited = prefs.read + plan.every
    }
    if (hasRead != null) prefs.isOffline = false
    return hasRead != null
  }

  /**
   * The app has one ReactHost, so this is the JavaScript of the open app when there is one. False when
   * the app is on the screen: then its connections do it.
   */
  private suspend fun read(host: ReactHost, readsValues: Boolean, isAsked: Boolean): Boolean {
    if (host.lifecycleState == LifecycleState.RESUMED) return false
    val about = Arguments.createMap().apply {
      putBoolean("asked", isAsked)
      putBoolean("values", readsValues)
      putString("networks", Reading.networks(applicationContext))
    }
    val tasks = HeadlessJsTaskContext.getInstance(host.started())
    val finished = CompletableDeferred<Unit>()
    var task: Int? = null
    val listener = object : HeadlessJsTaskEventListener {
      override fun onHeadlessJsTaskStart(taskId: Int) = Unit

      override fun onHeadlessJsTaskFinish(taskId: Int) {
        if (taskId == task) finished.complete(Unit)
      }
    }
    tasks.addTaskEventListener(listener)
    try {
      // The app can be opened at this moment. Then the task sees that itself and does nothing.
      task = tasks.startTask(HeadlessJsTaskConfig(TASK, about, 0, isAllowedInForeground = true))
      finished.await()
      return true
    } finally {
      tasks.removeTaskEventListener(listener)
      task?.let(tasks::finishTask)
    }
  }

  private suspend fun ReactHost.started(): ReactContext = currentReactContext ?: suspendCancellableCoroutine { waiting ->
    val listener = object : ReactInstanceEventListener {
      override fun onReactContextInitialized(context: ReactContext) {
        removeReactInstanceEventListener(this)
        if (waiting.isActive) waiting.resume(context)
      }
    }
    addReactInstanceEventListener(listener)
    waiting.invokeOnCancellation { removeReactInstanceEventListener(listener) }
    start()
  }

  internal companion object {
    /** Not the work that comes again and again. */
    const val ONCE = "once"

    /** For a widget that was just set up: whatever the values are, it needs its own. */
    const val IS_NEW = "new"
    private const val TASK = "PocketopReading"

    /** Starting JavaScript, 25 seconds for the machines, and some to spare. */
    private const val PATIENCE_MS = 60_000L
  }
}
