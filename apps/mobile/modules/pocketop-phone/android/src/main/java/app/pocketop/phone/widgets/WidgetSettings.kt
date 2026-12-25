package app.pocketop.phone.widgets

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit
import org.json.JSONArray
import org.json.JSONObject

/** What the person has chosen for each widget, by the number that Android gave it. */
internal class WidgetSettings(context: Context) {
  /**
   * `shows` is the value of the widgets with one graph, one number or the programs, such as `cpu`.
   * `picked` is for the services alone: what they and the containers are called in the data.
   */
  class One(val machine: String, val shows: String, val picked: List<String> = emptyList())

  private val prefs: SharedPreferences = context.getSharedPreferences("pocketop.widgets", Context.MODE_PRIVATE)

  operator fun get(id: Int): One? = prefs.getString("$id", null)?.let {
    val saved = JSONObject(it)
    // Missing in what an older version saved.
    val picked = saved.optJSONArray("picked")
    One(saved.getString("machine"), saved.getString("shows"), List(picked?.length() ?: 0) { index -> picked!!.getString(index) })
  }

  operator fun set(id: Int, one: One) =
    prefs.edit {
      putString("$id", JSONObject().put("machine", one.machine).put("shows", one.shows).put("picked", JSONArray(one.picked)).toString())
    }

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
