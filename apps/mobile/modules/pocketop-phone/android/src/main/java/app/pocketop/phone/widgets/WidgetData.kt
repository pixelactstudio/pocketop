package app.pocketop.phone.widgets

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/**
 * The file that src/lib/widgets.ts writes, where every field is explained. All words in it are ready
 * to be shown. Never text from it as anything but text.
 */
internal class WidgetData(val theme: String, val machines: List<Machine>, val spans: List<Span>) {
  class Machine(
    val id: String,
    val name: String,
    val link: String,
    val isAway: Boolean,
    val time: Long?,
    val seen: Long?,
    val alerts: List<Alert>,
    /** By `cpu`, `memory`, `disk`, `network`, `disks`, `heat`, `power` and `battery`. What is unknown is missing. */
    val values: Map<String, Value>,
    /** Why the machine has no such value, by the same names. What nobody has asked for is not here. */
    val missing: Map<String, String> = emptyMap(),
    val disks: List<Disk> = emptyList(),
    /** By `cpu` and `memory`. Empty when nobody has asked yet. */
    val programs: Map<String, Programs> = emptyMap(),
    /** By the names in the settings of the widget. */
    val services: Map<String, Service> = emptyMap(),
  )

  /** `disk` is which one of the disks it is about, or null. */
  data class Alert(val id: String, val link: String, val severity: String, val message: String, val disk: Int?)

  class Disk(val name: String, val link: String, val used: String, val percent: Float, val free: String)

  class Programs(val unit: String, val rows: List<Program>)

  class Program(val name: String, val link: String, val value: String, val short: String, val mark: Mark?)

  /** `state` is `running`, `stopped`, `failed`, `gone` or `unknown`. */
  class Service(val name: String, val link: String, val state: String, val since: Long?, val mark: Mark?)

  /** A path on a grid of 24 by 24: a filled logo, or a sign of lines. */
  data class Mark(val path: String, val isFilled: Boolean)

  data class Value(
    val number: String,
    val unit: String,
    val beside: String,
    val percent: Float?,
    val curves: List<List<Point>>,
    val top: Float?,
    val isCharging: Boolean,
    /** How high each layer below the first one reaches, for each point of the curve. */
    val layers: List<List<Float>> = emptyList(),
  )

  data class Point(val time: Long, val value: Float)

  data class Span(val id: String, val from: Long, val to: Long?, val severity: String)

  /** Without the alerts that were ignored on their message, before JavaScript has written that. */
  fun without(ignored: Set<String>): WidgetData = if (ignored.isEmpty()) this else WidgetData(
    theme,
    machines.map { machine ->
      with(machine) {
        Machine(id, name, link, isAway, time, seen, alerts.filter { it.id !in ignored }, values, missing, disks, programs, services)
      }
    },
    spans.filter { it.id !in ignored },
  )

  companion object {
    val NOTHING = WidgetData("system", emptyList(), emptyList())

    /** Nothing when the file has another form, such as that of another version of the app. */
    fun parse(text: String): WidgetData = try {
      val all = JSONObject(text)
      WidgetData(all.getString("theme"), all.getJSONArray("machines").map(::machine), all.getJSONArray("spans").map(::span))
    } catch (_: JSONException) {
      NOTHING
    }

    /**
     * After an update of the app, the file of the version before is there until the next reading. What
     * it does not have yet is empty here, so that the widgets do not lose what they show.
     */
    private fun machine(one: JSONObject): Machine {
      val values = one.getJSONObject("values")
      return Machine(
        id = one.getString("id"),
        name = one.getString("name"),
        link = one.getString("link"),
        isAway = one.getBoolean("away"),
        time = one.longOrNull("time"),
        seen = one.longOrNull("seen"),
        alerts = one.getJSONArray("alerts").map {
          Alert(it.getString("id"), it.getString("link"), it.getString("severity"), it.getString("message"), diskOf(it))
        },
        values = values.keys().asSequence().filter { !values.isNull(it) }.associateWith { value(values.getJSONObject(it)) },
        missing = one.optJSONObject("missing")?.let { all -> all.keys().asSequence().associateWith(all::getString) }.orEmpty(),
        disks = one.optJSONArray("disks")?.map {
          Disk(it.getString("name"), it.getString("link"), it.getString("used"), it.getDouble("percent").toFloat(), it.getString("free"))
        }.orEmpty(),
        programs = one.optJSONObject("programs")?.let { all -> all.keys().asSequence().associateWith { programs(all.getJSONObject(it)) } }.orEmpty(),
        services = one.optJSONArray("services")?.map { it.getString("pick") to service(it) }?.toMap().orEmpty(),
      )
    }

    /** The version before only said `isDisk`, for the fullest one. */
    private fun diskOf(alert: JSONObject): Int? =
      if (alert.has("isDisk")) 0.takeIf { alert.getBoolean("isDisk") } else if (alert.isNull("disk")) null else alert.getInt("disk")

    private fun programs(one: JSONObject) = Programs(
      one.getString("unit"),
      one.getJSONArray("rows").map { Program(it.getString("name"), it.getString("link"), it.getString("value"), it.getString("short"), mark(it)) },
    )

    private fun service(one: JSONObject) =
      Service(one.getString("name"), one.getString("link"), one.getString("state"), one.longOrNull("since"), mark(one))

    private fun mark(row: JSONObject): Mark? = row.optJSONObject("mark")?.let { Mark(it.getString("path"), it.getBoolean("filled")) }

    private fun value(one: JSONObject) = Value(
      number = one.getString("number"),
      unit = one.getString("unit"),
      beside = one.getString("beside"),
      percent = one.floatOrNull("percent"),
      curves = one.getJSONArray("curves").let { curves -> List(curves.length()) { points(curves.getJSONArray(it)) } },
      top = one.floatOrNull("top"),
      isCharging = one.getBoolean("charging"),
      layers = one.getJSONArray("layers").let { layers -> List(layers.length()) { heights(layers.getJSONArray(it)) } },
    )

    private fun points(curve: JSONArray) = List(curve.length()) {
      val point = curve.getJSONArray(it)
      Point(point.getLong(0), point.getDouble(1).toFloat())
    }

    private fun heights(layer: JSONArray) = List(layer.length()) { layer.getDouble(it).toFloat() }

    private fun span(one: JSONObject) =
      Span(one.getString("id"), one.getLong("from"), one.longOrNull("to"), one.getString("severity"))

    private fun <T> JSONArray.map(read: (JSONObject) -> T): List<T> = List(length()) { read(getJSONObject(it)) }
    private fun JSONObject.longOrNull(name: String): Long? = if (isNull(name)) null else getLong(name)
    private fun JSONObject.floatOrNull(name: String): Float? = if (isNull(name)) null else getDouble(name).toFloat()
  }
}
