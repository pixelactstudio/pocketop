package app.pocketop.phone

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit

/**
 * An update of the app that is on its way, or the last one that did not happen. [from] is the version
 * before it, and [problem] why it ended.
 */
internal data class Update(val from: String, val to: String, val problem: String? = null)

/**
 * The few things that Kotlin has to know while JavaScript does not run. JavaScript says its settings
 * again at every start, so that they cannot differ from its own files for long.
 */
internal class Prefs(context: Context) {
  private val prefs: SharedPreferences = context.getSharedPreferences("pocketop.phone", Context.MODE_PRIVATE)

  /** The person wants messages on this phone. Android can still forbid them. */
  var tells: Boolean
    get() = prefs.getBoolean("tells", false)
    set(value) = prefs.edit { putBoolean("tells", value) }

  var hasMachines: Boolean
    get() = prefs.getBoolean("machines", false)
    set(value) = prefs.edit { putBoolean("machines", value) }

  /** How often the widgets get new values, in milliseconds. Zero for only when the app is opened. */
  var every: Long
    get() = prefs.getLong("every", 15 * 60_000L)
    set(value) = prefs.edit { putLong("every", value) }

  /** When all values were read the last time, by the open app or in the background. Also in vain. */
  var read: Long
    get() = prefs.getLong("read", 0)
    set(value) = prefs.edit { putLong("read", value) }

  /** The same for the alerts, which every reading asks for. */
  var heard: Long
    get() = prefs.getLong("heard", 0)
    set(value) = prefs.edit { putLong("heard", value) }

  /** When the next values can be expected. */
  var awaited: Long
    get() = prefs.getLong("awaited", 0)
    set(value) = prefs.edit { putLong("awaited", value) }

  /** How many of them in a row came much too late: see [Turns.late]. */
  var late: Int
    get() = prefs.getInt("late", 0)
    set(value) = prefs.edit { putInt("late", value) }

  /** The longest time between two of them: see [Turns.gap]. */
  var gap: Long
    get() = prefs.getLong("gap", 0)
    set(value) = prefs.edit { putLong("gap", value) }

  /** When the battery saver was seen the last time. */
  var savedAt: Long
    get() = prefs.getLong("saved", 0)
    set(value) = prefs.edit { putLong("saved", value) }

  /** Somebody asked for new values, and the phone could not even try to reach the machines. */
  var isOffline: Boolean
    get() = prefs.getBoolean("offline", false)
    set(value) = prefs.edit { putBoolean("offline", value) }

  /**
   * The widgets that say "Reading", because somebody has tapped their time. Kept, because Android can
   * end the process meanwhile. Older than [TOUCH_MS] it counts for nothing, so none can get stuck.
   */
  fun touched(now: Long): Set<Int> = numbers(TOUCHED).filterValues { now - it in 0..TOUCH_MS }.keys.mapNotNull { it.toIntOrNull() }.toSet()

  val hasTouches: Boolean get() = numbers(TOUCHED).isNotEmpty()

  fun touch(id: Int, time: Long) = prefs.edit(commit = true) { putLong("$TOUCHED$id", time) }

  fun forgetTouches() = prefs.edit(commit = true) { numbers(TOUCHED).keys.forEach { remove(TOUCHED + it) } }

  /** Written at once: the app can be ended right after the switch was turned. */
  var locks: Boolean
    get() = prefs.getBoolean("locks", false)
    set(value) = prefs.edit(commit = true) { putBoolean("locks", value) }

  /** How long the app may be away before it is locked, in milliseconds. */
  var lockAfter: Long
    get() = prefs.getLong("lock after", 60_000L)
    set(value) = prefs.edit(commit = true) { putLong("lock after", value) }

  /** While the app locks: no picture of it in the recent apps. */
  var hides: Boolean
    get() = prefs.getBoolean("hides", true)
    set(value) = prefs.edit(commit = true) { putBoolean("hides", value) }

  /** Written at once: the installation ends the app. */
  var update: Update?
    get() = prefs.getString("update to", null)?.let {
      Update(prefs.getString("update from", null).orEmpty(), it, prefs.getString("update problem", null))
    }
    set(value) = prefs.edit(commit = true) {
      putString("update from", value?.from)
      putString("update to", value?.to)
      putString("update problem", value?.problem)
    }

  /** Android was asked for the permission to show messages. That happens once. */
  var asked: Boolean
    get() = prefs.getBoolean("asked", false)
    set(value) = prefs.edit { putBoolean("asked", value) }

  /** The alerts whose message was answered with "Ignore for a day", until JavaScript has saved them. */
  val ignored: Map<String, Long> get() = numbers(IGNORED)

  /** All whose name begins like this, by the rest of their name. */
  private fun numbers(beginning: String): Map<String, Long> = prefs.all.mapNotNull { (key, time) ->
    if (key.startsWith(beginning) && time is Long) key.removePrefix(beginning) to time else null
  }.toMap()

  fun ignore(id: String, time: Long) = prefs.edit(commit = true) { putLong(IGNORED + id, time) }

  fun forgetIgnored(ids: List<String>) = prefs.edit { ids.forEach { remove(IGNORED + it) } }

  companion object {
    /** A reading takes a minute at most, and some time until it begins. */
    const val TOUCH_MS = 75_000L
    private const val IGNORED = "ignored "
    private const val TOUCHED = "touched "
  }
}
