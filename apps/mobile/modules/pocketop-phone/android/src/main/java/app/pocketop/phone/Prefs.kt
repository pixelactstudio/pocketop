package app.pocketop.phone

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit

/**
 * The few things that Kotlin has to know while JavaScript does not run. JavaScript says the first
 * three again at every start, so that they cannot differ from its own files for long.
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

  /** Written at once: the app can be ended right after the switch was turned. */
  var locks: Boolean
    get() = prefs.getBoolean("locks", false)
    set(value) = prefs.edit(commit = true) { putBoolean("locks", value) }

  /** Android was asked for the permission to show messages. That happens once. */
  var asked: Boolean
    get() = prefs.getBoolean("asked", false)
    set(value) = prefs.edit { putBoolean("asked", value) }

  /** The alerts whose message was answered with "Ignore for a day", until JavaScript has saved them. */
  val ignored: Map<String, Long>
    get() = prefs.all.mapNotNull { (key, time) ->
      if (key.startsWith(IGNORED) && time is Long) key.removePrefix(IGNORED) to time else null
    }.toMap()

  fun ignore(id: String, time: Long) = prefs.edit(commit = true) { putLong(IGNORED + id, time) }

  fun forgetIgnored(ids: List<String>) = prefs.edit { ids.forEach { remove(IGNORED + it) } }

  private companion object {
    const val IGNORED = "ignored "
  }
}
