package app.pocketop.phone.widgets

import android.appwidget.AppWidgetManager
import android.content.Context
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.util.SizeF
import android.widget.RemoteViews
import app.pocketop.phone.Links
import app.pocketop.phone.R
import app.pocketop.phone.ReadAgainReceiver
import kotlin.math.roundToInt

// How the widgets look: this file, Layouts.kt, Pictures.kt and res. As in the design (page The app,
// frames "8 …"; component sets "Widget, …" on the page of the components).
//
// - What there is to show, with every state, stands in Looks.kt. Nothing here decides anything.
// - Each widget is drawn again as a whole: a ground, and one picture for each piece of Layouts.kt.
// - The colours are those of src/ui/theme.ts, in res/values and values-night. With the theme of the
//   phone, Android 12 and later turns a widget dark together with the phone, pictures included.
// - The memory is in layers, one for each program, when the agent can say them.
// - Since Android 12 a widget is drawn once for each size that the launcher names.

/** Upright and sideways, in dp. A launcher that says nothing gets the smallest one. */
internal fun sizes(options: Bundle): List<SizeF> {
  if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
    @Suppress("DEPRECATION")
    val named = options.getParcelableArrayList<SizeF>(AppWidgetManager.OPTION_APPWIDGET_SIZES)
    // Each size has its own pictures, and Android limits their memory. Two or four are usual.
    if (!named.isNullOrEmpty()) return named.distinct().take(4)
  }
  fun of(key: String, other: Int) = options.getInt(key).takeIf { it > 0 }?.toFloat() ?: other.toFloat()
  val upright = SizeF(of(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 186), of(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 192))
  val sideways = SizeF(of(AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH, 186), of(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 192))
  return listOf(upright, sideways).distinct()
}

internal fun draw(context: Context, id: Int, look: Look, options: Bundle, theme: String): RemoteViews {
  val painter = Painter(context, id, theme)
  val sizes = sizes(options)
  return when {
    sizes.size == 1 -> painter.views(look, sizes[0])
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> RemoteViews(sizes.associateWith { painter.views(look, it) })
    else -> RemoteViews(painter.views(look, sizes[1]), painter.views(look, sizes[0]))
  }
}

/** Turns pieces into views, in the theme of the app, which can differ from that of the phone. */
private class Painter(private val context: Context, private val id: Int, private val theme: String) {
  private val pictures = Pictures(context)
  private val density = context.resources.displayMetrics.density
  private val corner = context.resources.getDimension(R.dimen.pocketop_corner) / density
  private val light = colors(Configuration.UI_MODE_NIGHT_NO)
  private val dark = colors(Configuration.UI_MODE_NIGHT_YES)

  private fun colors(night: Int): Context {
    val configuration = Configuration(context.resources.configuration)
    configuration.uiMode = configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK.inv() or night
    return context.createConfigurationContext(configuration)
  }

  private fun Context.color(ink: Ink) = getColor(
    when (ink) {
      Ink.SHEET -> R.color.pocketop_widget_sheet
      Ink.TRACK -> R.color.pocketop_widget_track
      Ink.RAISED -> R.color.pocketop_widget_raised
      Ink.MARK -> R.color.pocketop_widget_mark
      Ink.TEXT -> R.color.pocketop_widget_text
      Ink.QUIET -> R.color.pocketop_widget_quiet
      Ink.FAINT -> R.color.pocketop_widget_faint
      Ink.ACCENT -> R.color.pocketop_widget_accent
      Ink.SECOND -> R.color.pocketop_widget_second
      Ink.OLD -> R.color.pocketop_widget_old
      Ink.WARNING -> R.color.pocketop_widget_warning
      Ink.WARNING_FILL -> R.color.pocketop_widget_warning_fill
      Ink.CRITICAL -> R.color.pocketop_widget_critical
      Ink.CHARGING -> R.color.pocketop_widget_charging
      Ink.LAYER1 -> R.color.pocketop_widget_layer1
      Ink.LAYER2 -> R.color.pocketop_widget_layer2
      Ink.LAYER3 -> R.color.pocketop_widget_layer3
      Ink.LAYER4 -> R.color.pocketop_widget_layer4
      Ink.LAYER5 -> R.color.pocketop_widget_layer5
      Ink.LAYER_REST -> R.color.pocketop_widget_layer_rest
    },
  )

  private fun RemoteViews.tint(id: Int, ink: Ink) {
    if (theme == "system" && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      setColorInt(id, "setColorFilter", light.color(ink), dark.color(ink))
    } else {
      val night = context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
      val isDark = if (theme == "system") night == Configuration.UI_MODE_NIGHT_YES else theme == "dark"
      setInt(id, "setColorFilter", (if (isDark) dark else light).color(ink))
    }
  }

  fun views(look: Look, size: SizeF): RemoteViews {
    val views = RemoteViews(context.packageName, R.layout.pocketop_widget)
    views.tint(android.R.id.background, Ink.SHEET)
    views.setOnClickPendingIntent(R.id.widget, tap(look.link))
    views.setContentDescription(R.id.widget, says(look))
    views.removeAllViews(R.id.stage)
    for (piece in pieces(look, size.width, size.height, pictures)) views.addView(R.id.stage, view(piece, size))
    return views
  }

  private fun tap(link: String) = if (link == Looks.READ_AGAIN) ReadAgainReceiver.tap(context, id) else Links.open(context, link)

  private fun px(dp: Float) = (dp * density).roundToInt()

  /** A layout that is as large as the widget, with one picture that its padding puts in place. */
  private fun view(piece: Piece, size: SizeF): RemoteViews {
    val (box, draws) = piece
    // Curves from edge to edge stay at the foot and stretch with the widget.
    val isAcross = (draws is Draws.Curve || draws is Draws.Area) && box.w >= size.width
    val layout = when {
      isAcross -> R.layout.pocketop_across
      piece.atEnd -> R.layout.pocketop_at_end
      else -> R.layout.pocketop_at
    }
    val view = RemoteViews(context.packageName, layout)
    val atFoot = if (isAcross && box.bottom >= size.height - 1) corner else 0f
    val picture = pictures.of(box, draws, atFoot)
    view.setImageViewBitmap(R.id.piece, picture)
    when {
      isAcross -> view.setViewPadding(R.id.at, 0, 0, 0, px(size.height - box.bottom))
      // The bitmap is rounded up to whole pixels, to the left of a right edge.
      piece.atEnd -> view.setViewPadding(R.id.at, 0, px(box.y), px(size.width - box.right), 0)
      else -> view.setViewPadding(R.id.at, px(box.x), px(box.y), 0, 0)
    }
    when (draws) {
      is Draws.Tap -> {
        view.setViewPadding(R.id.piece, 0, 0, px(box.w) - 1, px(box.h) - 1)
        view.setOnClickPendingIntent(R.id.piece, tap(draws.link))
        view.setContentDescription(R.id.piece, draws.says)
      }
      is Draws.Words -> {
        view.tint(R.id.piece, piece.ink)
        view.setContentDescription(R.id.piece, draws.text)
      }
      else -> view.tint(R.id.piece, piece.ink)
    }
    return view
  }

  /** What TalkBack reads for the whole widget. */
  private fun says(look: Look): String {
    val words = when (look) {
      is AllMachines -> listOf(look.title, look.headline.takeIf { look.severity != null }, look.second.takeIf { look.severity != null })
      is OneMachine -> listOf(
        look.name,
        look.cpu?.let { "CPU ${it.number}${it.unit}" },
        look.memory?.percent?.let { "Memory ${it.roundToInt()}%" },
        look.disk?.let { "Disk ${it.number}${it.unit}" },
      )
      is OneGraph -> listOf(look.title, look.name, look.value?.let { "${it.number} ${it.unit}" }, look.value?.beside, look.note)
      is BatteryLook -> listOf(look.name, look.value?.let { "Battery ${it.number}${it.unit}" }, look.second)
      is AlertsLook -> listOf(look.title, look.second)
      is ProgramsLook -> listOf(look.title, look.name, look.text) + look.rows.take(3).map { "${it.name} ${it.value}" }
      is ServicesLook -> listOf(look.name, look.title, look.first?.since, look.text)
      is SpaceLook -> listOf(look.title, look.name, look.text) + look.disks.map { "${it.name} ${it.used}, ${it.free}" }
      is NumberLook -> listOf(look.name, "${look.title} ${look.value}")
      is Missing -> listOf("Pocketop", look.text)
    }
    val read = look.age?.takeIf { it.time.isNotEmpty() }?.run {
      if (isReading) text else if (isOld) "old, read at $time" else "read at $time"
    }
    return (words + read).filterNot { it.isNullOrEmpty() }.joinToString()
  }
}
