package app.pocketop.phone.widgets

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.os.Bundle
import android.util.AtomicFile
import android.util.Log
import app.pocketop.phone.Prefs
import app.pocketop.phone.Reading
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors

internal enum class Kind(val key: String, val provider: Class<out Widget>) {
  ALL("all", AllMachinesWidget::class.java),
  MACHINE("machine", OneMachineWidget::class.java),
  GRAPH("graph", OneGraphWidget::class.java),
  BATTERY("battery", BatteryWidget::class.java),
  ALERTS("alerts", AlertsWidget::class.java),
}

/** Android calls these, also while nothing else of the app runs. They never need JavaScript. */
abstract class Widget : AppWidgetProvider() {
  /** Also every half hour, so that values get grey when the phone cannot read any more. */
  override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) =
    Widgets.updateAfter(context, goAsync())

  override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) =
    Widgets.updateAfter(context, goAsync())

  override fun onDeleted(context: Context, ids: IntArray) {
    WidgetSettings(context).remove(ids)
    Reading.follow(context)
  }

  /** The first one of its kind. */
  override fun onEnabled(context: Context) = Reading.follow(context)
}

class AllMachinesWidget : Widget()
class OneMachineWidget : Widget()
class OneGraphWidget : Widget()
class BatteryWidget : Widget()
class AlertsWidget : Widget()

internal object Widgets {
  private fun file(context: Context) = AtomicFile(File(context.filesDir, "widgets.json"))

  @Synchronized
  fun write(context: Context, text: String) {
    val file = file(context)
    val out = file.startWrite()
    try {
      out.write(text.toByteArray())
      file.finishWrite(out)
    } catch (error: IOException) {
      file.failWrite(out)
      throw error
    }
  }

  private fun read(context: Context): WidgetData {
    val text = try {
      String(file(context).readFully())
    } catch (_: IOException) {
      return WidgetData.NOTHING
    }
    return WidgetData.parse(text).without(Prefs(context).ignored.keys)
  }

  private fun idsOf(context: Context, kind: Kind): IntArray =
    AppWidgetManager.getInstance(context)?.getAppWidgetIds(ComponentName(context, kind.provider)) ?: IntArray(0)

  fun exist(context: Context): Boolean = Kind.entries.any { idsOf(context, it).isNotEmpty() }

  /** The machines whose memory a widget shows. */
  fun withMemory(context: Context): List<String> {
    val settings = WidgetSettings(context)
    return idsOf(context, Kind.GRAPH).toList().mapNotNull { settings[it] }.filter { it.shows == "memory" }.map { it.machine }.distinct()
  }

  /** Null for a number that belongs to no widget of this app. */
  fun kindOf(context: Context, id: Int): Kind? {
    val provider = AppWidgetManager.getInstance(context)?.getAppWidgetInfo(id)?.provider ?: return null
    return Kind.entries.find { provider == ComponentName(context, it.provider) }
  }

  private val drawing = Executors.newSingleThreadExecutor()

  /** The same on another thread, for what Android calls on the main one. Ends its broadcast afterwards. */
  fun updateAfter(context: Context, broadcast: BroadcastReceiver.PendingResult? = null) = drawing.execute {
    try {
      update(context)
    } finally {
      broadcast?.finish()
    }
  }

  @Synchronized
  fun update(context: Context) {
    val widgets = Kind.entries.flatMap { kind -> idsOf(context, kind).map { it to kind } }
    if (widgets.isEmpty()) return
    val manager = AppWidgetManager.getInstance(context)
    val settings = WidgetSettings(context)
    val data = read(context)
    val looks = Looks(data, System.currentTimeMillis())
    for ((id, kind) in widgets) {
      try {
        val options = manager.getAppWidgetOptions(id)
        manager.updateAppWidget(id, draw(context, looks.of(kind, id, settings[id]), options, data.theme))
      } catch (error: RuntimeException) {
        // Such as a launcher that takes no more pictures. The other widgets go on.
        Log.w("Pocketop", "widget $id", error)
      }
    }
  }
}
