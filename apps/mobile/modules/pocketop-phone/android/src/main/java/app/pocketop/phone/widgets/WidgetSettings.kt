package app.pocketop.phone.widgets

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit
import org.json.JSONObject

/** What the person has chosen for each widget, by the number that Android gave it. */
internal class WidgetSettings(context: Context) {
  /** `shows` is only for the widget with one graph: `cpu`, `memory`, `network` or `disks`. */
  class One(val machine: String, val shows: String)

  private val prefs: SharedPreferences = context.getSharedPreferences("pocketop.widgets", Context.MODE_PRIVATE)

  operator fun get(id: Int): One? = prefs.getString("$id", null)?.let {
    val saved = JSONObject(it)
    One(saved.getString("machine"), saved.getString("shows"))
  }

  operator fun set(id: Int, one: One) =
    prefs.edit { putString("$id", JSONObject().put("machine", one.machine).put("shows", one.shows).toString()) }

  fun remove(ids: IntArray) = prefs.edit {
    ids.forEach {
      remove("$it")
      remove("$DRAWN$it")
    }
  }

  /** A number that stands for everything the widget showed when it was drawn the last time. */
  fun drawn(id: Int): Int = prefs.getInt("$DRAWN$id", 0)

  fun setDrawn(id: Int, sign: Int) = prefs.edit { putInt("$DRAWN$id", sign) }

  private companion object {
    const val DRAWN = "drawn "
  }
}
