package app.pocketop.phone.widgets

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.os.Bundle
import android.provider.Settings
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
  PROGRAMS("programs", ProgramsWidget::class.java),
  SERVICES("services", ServicesWidget::class.java),
  SPACE("space", DiskSpaceWidget::class.java),
  NUMBER("number", OneNumberWidget::class.java),
}

/** Android calls these, also while nothing else of the app runs. They never need JavaScript. */
abstract class Widget : AppWidgetProvider() {
  /**
   * Also every half hour. Then values get grey when the phone cannot read any more, and it is another
   * way to a reading, for a phone that holds back the work.
   */
  override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
    Reading.ifDue(context)
    Widgets.updateAfter(context, goAsync())
  }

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
class ProgramsWidget : Widget()
class ServicesWidget : Widget()
class DiskSpaceWidget : Widget()
class OneNumberWidget : Widget()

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

  /** The kind of every widget on the home screen, also of those without a machine. */
  fun kinds(context: Context): List<String> = Kind.entries.flatMap { kind -> idsOf(context, kind).map { kind.key } }

  /** What each widget with a machine is set to, from which JavaScript knows what to read for it. */
  fun there(context: Context): List<Map<String, Any>> {
    val settings = WidgetSettings(context)
    val manager = AppWidgetManager.getInstance(context) ?: return emptyList()
    return Kind.entries.flatMap { kind ->
      idsOf(context, kind).toList().mapNotNull { id ->
        val one = settings[id] ?: return@mapNotNull null
        val isLarge = kind == Kind.MACHINE && sizes(manager.getAppWidgetOptions(id)).any { it.height >= OneMachine.LARGE }
        mapOf("kind" to kind.key, "machine" to one.machine, "shows" to one.shows, "picked" to one.picked, "isLarge" to isLarge)
      }
    }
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

  /**
   * What else decides how a widget looks. Android forgets the pictures when the phone or the app is
   * new, which the count of the starts and the time of the update say. A few times a day all are drawn
   * again, should they ever be lost in another way.
   */
  private fun phone(context: Context, now: Long): List<Any> {
    val configuration = context.resources.configuration
    return listOf(
      configuration.uiMode, configuration.densityDpi, configuration.fontScale,
      Settings.Global.getInt(context.contentResolver, Settings.Global.BOOT_COUNT, 0),
      context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime,
      now / DRAWN_FOR_MS,
    )
  }

  private const val DRAWN_FOR_MS = 6 * 3_600_000L

  /** Draws the widgets that show something else than before. */
  @Synchronized
  fun update(context: Context) {
    val widgets = Kind.entries.flatMap { kind -> idsOf(context, kind).map { it to kind } }
    if (widgets.isEmpty()) return
    val manager = AppWidgetManager.getInstance(context)
    val settings = WidgetSettings(context)
    val data = read(context)
    val now = System.currentTimeMillis()
    val prefs = Prefs(context)
    val state = Phone(prefs.every, prefs.touched(now), prefs.isOffline)
    val looks = Looks(data, now, state)
    // Without the time of the drawing, which alone is no reason to draw again.
    val signs = Looks(data, now, state, to = 0)
    val phone = phone(context, now)
    for ((id, kind) in widgets) {
      try {
        val options = manager.getAppWidgetOptions(id)
        val sign = listOf(signs.of(kind, id, settings[id]), sizes(options), data.theme, phone).hashCode()
        if (sign == settings.drawn(id)) continue
        manager.updateAppWidget(id, draw(context, id, looks.of(kind, id, settings[id]), options, data.theme))
        settings.setDrawn(id, sign)
      } catch (error: RuntimeException) {
        // Such as a launcher that takes no more pictures. The other widgets go on.
        Log.w("Pocketop", "widget $id", error)
      }
    }
  }
}
