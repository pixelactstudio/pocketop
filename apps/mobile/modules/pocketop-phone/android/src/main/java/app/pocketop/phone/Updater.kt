package app.pocketop.phone

import android.app.Activity
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import androidx.core.content.IntentCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.net.URL
import java.security.MessageDigest
import javax.net.ssl.HttpsURLConnection
import kotlin.concurrent.thread
import kotlinx.coroutines.delay

/**
 * Updates the app from its releases on GitHub, and only after the person asked for it. Lives outside
 * of any screen, so it goes on when the page is left, and a notification says how far it is. The
 * types are in index.ts of this module.
 */
internal object Updater {
  private const val RELEASES = "https://github.com/pixelactstudio/pocketop/releases/download"
  private const val APK = "pocketop-android.apk"

  private var step = "idle"
  private var version: String? = null
  private var done = 0L
  private var total = 0L
  private var problem: String? = null

  /** The dialog of Android, until it is answered. */
  private var question: Intent? = null

  /** How far Android was when it asked. It only goes on after a yes. */
  private var asked = 0f

  /** Whose answers count. In a new process that of any session, and 0 while there is none yet. */
  private var session: Int? = null

  @Synchronized
  fun isOurs(id: Int): Boolean = session.let { it == null || it == id }

  @Synchronized
  fun state(): Map<String, Any?> = mapOf(
    "step" to step,
    "version" to version,
    "done" to done.toDouble(),
    "total" to total.toDouble(),
    "problem" to problem,
  )

  @Synchronized
  fun isBusy(): Boolean = step == "downloading" || step == "installing"

  @Synchronized
  private fun to(context: Context, step: String, done: Long = 0, total: Long = 0, problem: String? = null, question: Intent? = null) {
    this.step = step
    this.done = done
    this.total = total
    this.problem = problem
    this.question = question
    when (step) {
      "downloading" ->
        Messages.showUpdate(context, "Downloading Pocketop $version", null, if (total > 0) (done * 100 / total).toInt() else -1)
      "installing" -> Messages.showUpdate(context, "Preparing Pocketop $version", null, -1)
      "confirm" -> Messages.showUpdate(context, "Pocketop $version is ready", "Tap to install it.")
      "confirmed" -> Messages.hideUpdate(context)
      // Whoever has cancelled it knows that.
      else -> if (problem == null || problem == "cancelled") {
        Messages.hideUpdate(context)
      } else {
        Messages.showUpdate(context, "Pocketop was not updated", "Tap to see why.")
      }
    }
    PocketopPhoneModule.say("onUpdate")
  }

  @Synchronized
  fun ended(context: Context, problem: String?) {
    // Whoever cancelled may try again, and does not have to download it again for that.
    if (problem != "cancelled") clear(context)
    val prefs = Prefs(context)
    prefs.update = if (problem == null) null else prefs.update?.copy(problem = problem)
    to(context, "idle", problem = problem)
  }

  @Synchronized
  fun asks(context: Context, question: Intent, id: Int) {
    asked = context.packageManager.packageInstaller.getSessionInfo(id)?.progress ?: 0f
    to(context, "confirm", question = question)
  }

  /** Android says nothing when the person agrees, but then its installation moves on. */
  private class Progress(private val context: Context, private val id: Int) : PackageInstaller.SessionCallback() {
    override fun onProgressChanged(sessionId: Int, progress: Float) {
      if (sessionId == id) moved(context, id, progress)
    }

    override fun onFinished(sessionId: Int, success: Boolean) {
      if (sessionId == id) context.packageManager.packageInstaller.unregisterSessionCallback(this)
    }

    override fun onCreated(sessionId: Int) = Unit
    override fun onBadgingChanged(sessionId: Int) = Unit
    override fun onActiveChanged(sessionId: Int, active: Boolean) = Unit
  }

  @Synchronized
  private fun moved(context: Context, id: Int, progress: Float) {
    if (session == id && step == "confirm" && progress > asked) to(context, "confirmed")
  }

  /**
   * At the start of the process. Android ends the app to install its update, and can also end it
   * before that, so this finds out what has become of the last one.
   */
  @Synchronized
  fun resume(context: Context) {
    val prefs = Prefs(context)
    val last = prefs.update
    if (last?.problem != "cancelled" || last.from != installed(context)) clear(context)
    if (last == null) return
    val installed = installed(context)
    if (last.from != installed) {
      prefs.update = null
      Messages.showUpdate(context, "Pocketop was updated", "Version $installed is installed.")
      return
    }
    version = last.to
    // Said before, unless it was cut off just now.
    if (last.problem == null) ended(context, "stopped") else problem = last.problem
  }

  /** The app is on the screen, which says the same. */
  fun opened(context: Context) {
    if (!isBusy()) Messages.hideUpdate(context)
  }

  private fun installed(context: Context): String =
    context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()

  @Suppress("DEPRECATION") // Before Android 8, one setting counts for all apps.
  fun canInstall(context: Context): Boolean =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      context.packageManager.canRequestPackageInstalls()
    } else {
      Settings.Secure.getInt(context.contentResolver, Settings.Secure.INSTALL_NON_MARKET_APPS, 0) == 1
    }

  fun openInstallSettings(context: Context) {
    val intent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
    } else {
      Intent(Settings.ACTION_SECURITY_SETTINGS)
    }
    context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
  }

  private fun folder(context: Context) = File(context.cacheDir, "update")

  /** Also what a download that was cut off has left. */
  private fun clear(context: Context) {
    folder(context).deleteRecursively()
  }

  @Synchronized
  fun start(context: Context, version: String) {
    if (step != "idle" || !Release.isVersion(version)) return
    session = 0
    this.version = version
    Prefs(context).update = Update(installed(context), version)
    to(context, "downloading")
    // The download does not wait for this work, which can come late.
    val work = OneTimeWorkRequestBuilder<UpdateWorker>().setConstraints(Reading.anyNetwork()).build()
    WorkManager.getInstance(context).enqueueUniqueWork("update", ExistingWorkPolicy.REPLACE, work)
    thread {
      val problem = try {
        download(context, version)
        null
      } catch (failed: Release.Failed) {
        failed.problem
      } catch (failed: IOException) {
        Log.w("Pocketop", "update", failed)
        if (failed.message?.contains("ENOSPC") == true) "space" else "network"
      } catch (failed: Exception) {
        Log.w("Pocketop", "update", failed)
        "failed"
      }
      if (problem != null) ended(context, problem)
    }
  }

  private fun download(context: Context, version: String) {
    val folder = folder(context).apply { mkdirs() }
    val sums = get("$RELEASES/${Release.tagOf(version)}/SHA256SUMS") { input, _ -> Release.read(input, 64 * 1024) }
    val sum = Release.sumOf(sums, APK) ?: throw Release.Failed("missing")

    val apk = File(folder, APK)
    // Still there after a cancelled update. All nightly builds have the same name, so the sum decides.
    if (!apk.exists() || Release.sha256(apk) != sum) fetch(context, version, apk, sum)
    to(context, "installing")
    install(context, apk)
  }

  private fun fetch(context: Context, version: String, apk: File, sum: String) {
    val digest = MessageDigest.getInstance("SHA-256")
    get("$RELEASES/${Release.tagOf(version)}/$APK") { input, length ->
      if (length > Release.MOST_BYTES) throw Release.Failed("failed")
      // The file, and the copy of it that Android makes to install it.
      if (apk.parentFile!!.usableSpace < 2 * length) throw Release.Failed("space")
      apk.outputStream().use { output ->
        val buffer = ByteArray(64 * 1024)
        var done = 0L
        var told = 0L
        while (true) {
          val some = input.read(buffer)
          if (some < 0) break
          done += some
          if (done > Release.MOST_BYTES) throw Release.Failed("failed")
          output.write(buffer, 0, some)
          digest.update(buffer, 0, some)
          // By time and not by percent, so that a slow download moves too. Android drops notifications
          // that change more than five times a second.
          val now = SystemClock.elapsedRealtime()
          if (now - told >= 500) {
            told = now
            to(context, "downloading", done, length)
          }
        }
      }
    }
    if (Release.hex(digest) != sum) throw Release.Failed("checksum")
  }

  /** Over HTTPS only: Java does not follow a redirect to another protocol. */
  private fun <T> get(address: String, read: (InputStream, Long) -> T): T {
    val connection = URL(address).openConnection() as HttpsURLConnection
    try {
      connection.connectTimeout = 20_000
      connection.readTimeout = 30_000
      // The one of Android names the model of the phone.
      connection.setRequestProperty("User-Agent", "Pocketop")
      when (connection.responseCode) {
        200 -> return connection.inputStream.use { read(it, connection.contentLengthLong) }
        404 -> throw Release.Failed("missing")
        else -> throw Release.Failed("network")
      }
    } finally {
      connection.disconnect()
    }
  }

  private fun install(context: Context, apk: File) {
    val installer = context.packageManager.packageInstaller
    // One that was never answered would stay until the phone starts again.
    installer.mySessions.forEach { runCatching { installer.abandonSession(it.sessionId) } }
    val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
    params.setAppPackageName(context.packageName)
    params.setSize(apk.length())
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED)
    }
    val id = installer.createSession(params)
    synchronized(this) { session = id }
    installer.registerSessionCallback(Progress(context, id), Handler(Looper.getMainLooper()))
    try {
      installer.openSession(id).use { session ->
        session.openWrite(APK, 0, apk.length()).use { output ->
          apk.inputStream().use { it.copyTo(output) }
          session.fsync(output)
        }
        // Explicit, and mutable because Android adds its answer.
        val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
        val answer = PendingIntent.getBroadcast(
          context,
          id,
          Intent(context, UpdateReceiver::class.java),
          PendingIntent.FLAG_UPDATE_CURRENT or mutable,
        )
        session.commit(answer.intentSender)
      }
    } catch (failed: Exception) {
      runCatching { installer.abandonSession(id) }
      throw failed
    }
  }

  /** On the main thread. */
  fun confirm(activity: Activity?): Boolean {
    val intent = synchronized(this) { question } ?: return false
    val state = (activity as? LifecycleOwner)?.lifecycle?.currentState
    if (activity == null || state?.isAtLeast(Lifecycle.State.RESUMED) != true) return false
    activity.startActivity(intent)
    return true
  }
}

/**
 * Lasts as long as the download and does nothing else. Without any work, Android freezes the app soon
 * after it has left the screen, and the download with it.
 */
class UpdateWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
  override suspend fun doWork(): Result {
    while (Updater.isBusy()) delay(500)
    return Result.success()
  }
}

/** The answers of Android to an installation. */
class UpdateReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    // The new version is there. The start of the process, which this was for, has said so.
    if (intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) return
    // One that was abandoned for a new update answers as well.
    val id = intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1)
    if (!Updater.isOurs(id)) return
    val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
    if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
      val question = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java)
      if (question != null) Updater.asks(context, question, id) else Updater.ended(context, "failed")
    } else {
      Updater.ended(context, Release.problemOf(status))
    }
  }
}

/** The parts of an update that need no phone. */
internal object Release {
  /** Far above the size of the app. */
  const val MOST_BYTES = 500L * 1024 * 1024

  class Failed(val problem: String) : Exception(problem)

  private val VERSION = Regex("""(0|[1-9]\d{0,2})\.(0|[1-9]\d{0,2})\.(0|[1-9]\d{0,2})(-nightly\.\d{8}(\.[1-9]\d{0,4})?)?""")

  fun isVersion(text: String): Boolean = VERSION.matches(text)

  /** The release that has the files of that version. All nightly builds are in one. */
  fun tagOf(version: String): String = if ("-nightly." in version) "nightly" else "v$version"

  /** The SHA-256 of that file in a SHA256SUMS, in small letters. Null when it is not in there. */
  fun sumOf(sums: String, file: String): String? = sums.lineSequence().firstNotNullOfOrNull { line ->
    Regex("""([0-9a-fA-F]{64}) [ *](.+)""").matchEntire(line.trimEnd())
      ?.takeIf { it.groupValues[2] == file }
      ?.groupValues?.get(1)?.lowercase()
  }

  fun hex(digest: MessageDigest): String = digest.digest().joinToString("") { "%02x".format(it) }

  fun sha256(file: File): String {
    val digest = MessageDigest.getInstance("SHA-256")
    file.forEachBlock { bytes, length -> digest.update(bytes, 0, length) }
    return hex(digest)
  }

  fun read(input: InputStream, most: Int): String {
    val bytes = ByteArray(most + 1)
    var length = 0
    while (length < bytes.size) {
      val some = input.read(bytes, length, bytes.size - length)
      if (some < 0) return String(bytes, 0, length)
      length += some
    }
    throw Failed("failed")
  }

  /** Null for success. A conflict is what Android calls another signature. */
  fun problemOf(status: Int): String? = when (status) {
    PackageInstaller.STATUS_SUCCESS -> null
    PackageInstaller.STATUS_FAILURE_ABORTED -> "cancelled"
    PackageInstaller.STATUS_FAILURE_BLOCKED -> "blocked"
    PackageInstaller.STATUS_FAILURE_STORAGE -> "space"
    PackageInstaller.STATUS_FAILURE_CONFLICT -> "signature"
    else -> "failed"
  }
}
