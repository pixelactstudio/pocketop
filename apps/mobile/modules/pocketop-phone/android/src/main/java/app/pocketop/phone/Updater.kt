package app.pocketop.phone

import android.app.Activity
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.IntentCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.net.URL
import java.security.MessageDigest
import javax.net.ssl.HttpsURLConnection
import kotlin.concurrent.thread

/**
 * Updates the app from its releases on GitHub, and only after the person asked for it. Lives outside
 * of any screen, so it goes on when the page is left. The types are in index.ts of this module.
 */
internal object Updater {
  private const val RELEASES = "https://github.com/pixelactstudio/pocketop/releases/download"
  private const val APK = "pocketop-android.apk"

  private var step = "idle"
  private var percent = 0
  private var problem: String? = null

  /** The dialog of Android, until it is answered. */
  private var question: Intent? = null

  /** Whose answers count. In a new process that of any session, and 0 while there is none yet. */
  private var session: Int? = null

  @Synchronized
  fun isOurs(id: Int): Boolean = session.let { it == null || it == id }

  @Synchronized
  fun state(): Map<String, Any?> = mapOf("step" to step, "percent" to percent, "problem" to problem)

  @Synchronized
  private fun to(step: String, percent: Int = 0, problem: String? = null, question: Intent? = null) {
    this.step = step
    this.percent = percent
    this.problem = problem
    this.question = question
    PocketopPhoneModule.say("onUpdate")
  }

  fun ended(problem: String?) = to("idle", problem = problem)

  fun asks(question: Intent) = to("confirm", question = question)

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

  /** At the start of the process: what a download that was cut off has left. */
  fun clear(context: Context) {
    folder(context).deleteRecursively()
  }

  @Synchronized
  fun start(context: Context, version: String) {
    if (step != "idle" || !Release.isVersion(version)) return
    session = 0
    to("downloading")
    thread {
      val problem = try {
        download(context, version)
        null
      } catch (failed: Release.Failed) {
        failed.problem
      } catch (failed: IOException) {
        if (failed.message?.contains("ENOSPC") == true) "space" else "network"
      } catch (failed: Exception) {
        "failed"
      }
      // Android has its own copy by now. Before the next try can begin.
      clear(context)
      if (problem != null) ended(problem)
    }
  }

  private fun download(context: Context, version: String) {
    val folder = folder(context).apply { mkdirs() }
    val sums = get("$RELEASES/${Release.tagOf(version)}/SHA256SUMS") { input, _ -> Release.read(input, 64 * 1024) }
    val sum = Release.sumOf(sums, APK) ?: throw Release.Failed("missing")

    val apk = File(folder, APK)
    val digest = MessageDigest.getInstance("SHA-256")
    get("$RELEASES/${Release.tagOf(version)}/$APK") { input, length ->
      if (length > Release.MOST_BYTES) throw Release.Failed("failed")
      // The file, and the copy of it that Android makes to install it.
      if (folder.usableSpace < 2 * length) throw Release.Failed("space")
      apk.outputStream().use { output ->
        val buffer = ByteArray(64 * 1024)
        var done = 0L
        while (true) {
          val some = input.read(buffer)
          if (some < 0) break
          done += some
          if (done > Release.MOST_BYTES) throw Release.Failed("failed")
          output.write(buffer, 0, some)
          digest.update(buffer, 0, some)
          val now = if (length > 0) (done * 100 / length).toInt() else 0
          if (now != percent) to("downloading", now)
        }
      }
    }
    if (digest.digest().joinToString("") { "%02x".format(it) } != sum) throw Release.Failed("checksum")
    to("installing")
    install(context, apk)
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

/** The answers of Android to an installation. */
class UpdateReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    // One that was abandoned for a new update answers as well.
    if (!Updater.isOurs(intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1))) return
    val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
    if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
      val question = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java)
      if (question != null) Updater.asks(question) else Updater.ended("failed")
    } else {
      Updater.ended(Release.problemOf(status))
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
    PackageInstaller.STATUS_FAILURE_STORAGE -> "space"
    PackageInstaller.STATUS_FAILURE_CONFLICT -> "signature"
    else -> "failed"
  }
}
