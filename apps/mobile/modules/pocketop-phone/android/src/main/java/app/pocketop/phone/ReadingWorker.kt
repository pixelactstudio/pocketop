package app.pocketop.phone

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Build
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

/** When it is time to read. Without Android, so that the tests can ask it. */
internal object Turns {
  /** Also when the last reading lies ahead, because the clock of the phone was set back. */
  fun isDue(last: Long, every: Long, now: Long): Boolean = last > now || now - last >= every * 9 / 10

  /** One turn after the last reading, so that values the open app has just shown are not read again. */
  fun next(last: Long, every: Long, now: Long): Long = if (last > now) now else maxOf(now, last + every)
}

/**
 * Reading all machines in the background, as often as the person has chosen. Android can hold back
 * each way to that, so there are three: the work that comes again and again, the alarm with which
 * Android wakes the widgets every half hour, and a tap on the time of a widget.
 */
internal object Reading {
  private const val PERIODIC = "reading"
  private const val NOW = "reading now"

  /** After a tap, values that are only this old are new enough. */
  private const val JUST_READ_MS = 20_000L

  /** Only one at a time, whoever wanted it. */
  val turn = Mutex()

  /** Somebody has tapped, and the widgets say that it is read. */
  @Volatile
  var isAsked = false

  /** Starts, moves or ends the work, after something has changed that it depends on. */
  fun follow(context: Context) {
    val prefs = Prefs(context)
    val work = WorkManager.getInstance(context)
    if (prefs.every <= 0 || !prefs.hasMachines || !(prefs.tells || Widgets.exist(context))) {
      work.cancelUniqueWork(PERIODIC)
      return
    }
    val request = PeriodicWorkRequestBuilder<ReadingWorker>(prefs.every, TimeUnit.MILLISECONDS)
      .setConstraints(anyNetwork())
      .setNextScheduleTimeOverride(Turns.next(prefs.read, prefs.every, System.currentTimeMillis()))
      .build()
    work.enqueueUniquePeriodicWork(PERIODIC, ExistingPeriodicWorkPolicy.UPDATE, request)
  }

  /** Once more, for a widget that was just set up. By then the app has left the screen. */
  fun soon(context: Context) {
    val request = once(0L).setInitialDelay(3, TimeUnit.SECONDS).build()
    WorkManager.getInstance(context).enqueueUniqueWork(NOW, ExistingWorkPolicy.REPLACE, request)
  }

  /** A tap on a widget. */
  fun again(context: Context) = now(context, JUST_READ_MS)

  /** Android has woken the widgets. */
  fun ifDue(context: Context) {
    val prefs = Prefs(context)
    if (prefs.every > 0 && isNeeded(context) && Turns.isDue(prefs.read, prefs.every, System.currentTimeMillis())) {
      now(context, null)
    }
  }

  private fun now(context: Context, age: Long?) {
    val request = once(age)
    // Such a work also runs, and has the network, while the battery saver holds back all others. An
    // older Android would need a service in the foreground for it.
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      request.setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
    }
    WorkManager.getInstance(context).enqueueUniqueWork(NOW, ExistingWorkPolicy.KEEP, request.build())
  }

  /** `age` is how old the values have to be. Null for as old as the person has chosen. */
  private fun once(age: Long?) = OneTimeWorkRequestBuilder<ReadingWorker>()
    .setConstraints(anyNetwork())
    .setInputData(workDataOf(ReadingWorker.ONCE to true, ReadingWorker.AGE to age))

  /**
   * WorkManager's own "connected" means the internet, but machines at home can be reached while that
   * is down, and others only through a VPN. There has to be a condition: only for a work that asks for
   * a network does Android open it while the app is idle. Before Android 9 there is none.
   */
  private fun anyNetwork(): Constraints {
    val network = NetworkRequest.Builder().removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN).build()
    return Constraints.Builder().setRequiredNetworkRequest(network, NetworkType.NOT_REQUIRED).build()
  }

  /** The person can turn off messages in Android at any time, which nobody tells the app. */
  fun isNeeded(context: Context): Boolean {
    val prefs = Prefs(context)
    return prefs.hasMachines && (prefs.tells && Messages.areAllowed(context) || Widgets.exist(context))
  }

  private fun connectivity(context: Context) = context.getSystemService(ConnectivityManager::class.java)

  /** Android opens the network for the app a moment after the work has begun. */
  suspend fun hasNetwork(context: Context): Boolean = withTimeoutOrNull(NETWORK_MS) {
    while (connectivity(context).activeNetwork == null) delay(250)
    true
  } ?: false

  private const val NETWORK_MS = 5_000L

  /**
   * Changes when the phone joins another network. The active one alone stays the same below a VPN.
   */
  @Suppress("DEPRECATION")
  fun networks(context: Context): String =
    connectivity(context).allNetworks.map { it.networkHandle }.sorted().joinToString()
}

/** A tap on the time of a widget. */
class ReadAgainReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) = Reading.again(context.applicationContext)
}

/**
 * Runs the headless task of src/background.ts. It does so itself and not through the service of
 * React Native, because Android does not let an app start a service from the background.
 */
class ReadingWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
  /** Always a success: trying again before the next turn would only cost battery. */
  override suspend fun doWork(): Result {
    val isOnce = inputData.getBoolean(ONCE, false)
    if (Reading.isNeeded(applicationContext)) Reading.turn.withLock { takeTurn() }
    // The next turn is one after this one.
    if (isOnce) Reading.follow(applicationContext)
    return Result.success()
  }

  private suspend fun takeTurn() {
    val context = applicationContext
    val prefs = Prefs(context)
    val age = inputData.getLong(AGE, -1).takeIf { it >= 0 }
    // Another work can have read meanwhile.
    val every = age ?: prefs.every.takeIf { it > 0 } ?: return
    if (!Turns.isDue(prefs.read, every, System.currentTimeMillis()) || !Reading.hasNetwork(context)) return
    try {
      if (age != null && age > 0) {
        Reading.isAsked = true
        Widgets.update(context)
      }
      // Also ends a JavaScript that hangs. Android would allow 10 minutes.
      val hasRead = withTimeoutOrNull(PATIENCE_MS) {
        withContext(Dispatchers.Main) { read((context as ReactApplication).reactHost!!, isAsked = age != null) }
      }
      if (hasRead == false) return
      // Also when no machine has answered: the next attempt is the next turn.
      prefs.read = System.currentTimeMillis()
      prefs.turn = prefs.read
    } finally {
      if (Reading.isAsked) {
        Reading.isAsked = false
        Widgets.update(context)
      }
    }
  }

  /**
   * The app has one ReactHost, so this is the JavaScript of the open app when there is one. False when
   * the app is on the screen: then its connections do it.
   */
  private suspend fun read(host: ReactHost, isAsked: Boolean): Boolean {
    if (host.lifecycleState == LifecycleState.RESUMED) return false
    val about = Arguments.createMap().apply {
      putBoolean("asked", isAsked)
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
    const val AGE = "age"
    private const val TASK = "PocketopReading"

    /** Starting JavaScript, 25 seconds for the machines, and some to spare. */
    private const val PATIENCE_MS = 60_000L
  }
}
