package app.pocketop.phone

import android.content.Context
import android.net.ConnectivityManager
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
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
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** Reading all machines every 15 minutes, the shortest time that Android allows. */
internal object Reading {
  private const val PERIODIC = "reading"
  private const val NOW = "reading now"

  /** Starts or ends it, after something has changed that it depends on. */
  fun follow(context: Context) {
    val prefs = Prefs(context)
    val work = WorkManager.getInstance(context)
    if (prefs.hasMachines && (prefs.tells || Widgets.exist(context))) {
      val request = PeriodicWorkRequestBuilder<ReadingWorker>(15, TimeUnit.MINUTES).build()
      work.enqueueUniquePeriodicWork(PERIODIC, ExistingPeriodicWorkPolicy.KEEP, request)
    } else {
      work.cancelUniqueWork(PERIODIC)
    }
  }

  /** Once more, for a widget that was just set up. By then the app has left the screen. */
  fun soon(context: Context) {
    val request = OneTimeWorkRequestBuilder<ReadingWorker>()
      .setInitialDelay(3, TimeUnit.SECONDS)
      .build()
    WorkManager.getInstance(context).enqueueUniqueWork(NOW, ExistingWorkPolicy.REPLACE, request)
  }

  /** The person can turn off messages in Android at any time, which nobody tells the app. */
  fun isNeeded(context: Context): Boolean {
    val prefs = Prefs(context)
    return prefs.hasMachines && (prefs.tells && Messages.areAllowed(context) || Widgets.exist(context))
  }

  /**
   * Any network will do. WorkManager only knows "connected to the internet", and machines at home can
   * be reached while the internet is down.
   */
  fun isPossible(context: Context): Boolean =
    context.getSystemService(ConnectivityManager::class.java).activeNetwork != null
}

/**
 * Runs the headless task of src/background.ts. It does so itself and not through the service of
 * React Native, because Android does not let an app start a service from the background.
 */
class ReadingWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
  /** Always a success: trying again before the next turn would only cost battery. */
  override suspend fun doWork(): Result {
    if (!Reading.isNeeded(applicationContext) || !Reading.isPossible(applicationContext)) return Result.success()
    // Also ends a JavaScript that hangs. Android would allow 10 minutes.
    withTimeoutOrNull(PATIENCE_MS) {
      withContext(Dispatchers.Main) { read((applicationContext as ReactApplication).reactHost!!) }
    }
    return Result.success()
  }

  /** The app has one ReactHost, so this is the JavaScript of the open app when there is one. */
  private suspend fun read(host: ReactHost) {
    // Then the connections of the app do it.
    if (host.lifecycleState == LifecycleState.RESUMED) return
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
      task = tasks.startTask(HeadlessJsTaskConfig(TASK, Arguments.createMap(), 0, isAllowedInForeground = true))
      finished.await()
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

  private companion object {
    const val TASK = "PocketopReading"

    /** Starting JavaScript, 25 seconds for the machines, and some to spare. */
    const val PATIENCE_MS = 60_000L
  }
}
