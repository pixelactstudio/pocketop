package app.pocketop.phone.widgets

import app.pocketop.phone.widgets.WidgetData.Mark
import app.pocketop.phone.widgets.WidgetData.Point
import app.pocketop.phone.widgets.WidgetData.Value
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// Where everything stands, in dp, as in the component sets "Widget, …" of the design. There is no
// Android in this file, so the tests walk through all sizes. Drawing.kt turns the pieces into views,
// Pictures.kt into pixels. A cell that is larger than in the design gets larger graphs and gaps, the
// type stays.

/** The colours of src/ui/theme.ts that widgets use. Their values are in res/values and values-night. */
internal enum class Ink {
  SHEET, TRACK, RAISED, MARK, TEXT, QUIET, FAINT, ACCENT, SECOND, OLD, WARNING, WARNING_FILL, CRITICAL, CHARGING,
  LAYER1, LAYER2, LAYER3, LAYER4, LAYER5, LAYER_REST,
}

/**
 * The text styles of the design. `spacing` is in percent of the size. `most` limits how far the large
 * text of the phone enlarges it, as in src/ui/text.tsx.
 */
internal enum class Style(
  val size: Float,
  val line: Float,
  val weight: Int,
  val spacing: Float,
  val hasEqualDigits: Boolean,
  val most: Float,
) {
  NUMBER(56f, 60f, 600, -4f, true, 1.3f),
  FIGURE(24f, 30f, 600, -2f, true, 1.5f),
  SECTION(18f, 24f, 600, -1f, false, 1.5f),
  CIRCLE(18f, 24f, 600, -2f, true, 1.15f),
  HEADLINE(17f, 22f, 500, -0.5f, false, 1.5f),
  ROW(16f, 22f, 500, -0.5f, false, 1.5f),
  VALUE(16f, 22f, 600, -0.5f, true, 1.5f),
  LINE(15f, 20f, 500, -0.25f, true, 1.5f),
  TEXT(14f, 20f, 400, 0f, true, 2f),
  MEDIUM(14f, 20f, 500, 0f, true, 1.5f),
  SMALL(12f, 16f, 500, 0f, true, 1.5f),
  ;

  /** From the top of its line to where the letters stand, for Geist. */
  fun baseline(scale: Float) = scale * (line / 2 + 0.355f * size)
}

/** The signs of src/ui/icons.ts, and the logo. */
internal enum class Glyph { WARNING, CRITICAL, FINE, AWAY, BATTERY, CHARGING, ASLEEP, STOPPED, AGAIN, LOGO }

internal data class Box(val x: Float, val y: Float, val w: Float, val h: Float) {
  val right get() = x + w
  val bottom get() = y + h
}

internal data class Dot(val x: Float, val y: Float)

/** What one piece shows. Everything inside it is relative to its box. */
internal sealed interface Draws {
  /** One line, cut with … at the width of the box. */
  data class Words(val text: String, val style: Style, val scale: Float) : Draws

  data class Sign(val glyph: Glyph) : Draws

  /** Of a program or service. Nothing when Android cannot read its path. */
  data class Logo(val mark: Mark) : Draws

  /** Rectangles with round corners, all cut to the shape of the box: bars, the strip, a disc. */
  data class Shapes(val shapes: List<Box>, val radius: Float, val outer: Float) : Draws

  /** Of a circle, from the top on, clockwise. */
  data class Arc(val degrees: Float, val stroke: Float) : Draws

  /** `fade` is how strong the area below the line begins, 0 for none. */
  data class Curve(val parts: List<List<Dot>>, val stroke: Float, val fade: Float) : Draws

  /** All below the dots, down to the foot. */
  data class Area(val parts: List<List<Dot>>) : Draws

  /** Nothing to see: what a tap opens or [Looks.READ_AGAIN], and what TalkBack says. */
  data class Tap(val link: String, val says: String) : Draws
}

/** `atEnd` for what stays at the right edge when the widget is wider than it said. */
internal data class Piece(val box: Box, val draws: Draws, val ink: Ink = Ink.TEXT, val atEnd: Boolean = false)

/** How large text is on this phone. */
internal interface Type {
  /** Of the large text setting, at most `style.most`. */
  fun scale(style: Style): Float

  /** In dp. */
  fun width(text: String, style: Style, scale: Float): Float
}

internal fun pieces(look: Look, width: Float, height: Float, type: Type): List<Piece> {
  val widget = Layout(width, height, type)
  with(widget) {
    when (look) {
      is AllMachines -> if (height >= HIGH) list(look) else rings(look)
      is OneMachine -> when {
        isNarrow -> narrow(look.name, "CPU", look.age, look.cpu, look.to)
        height >= MIDDLE -> tall(look)
        else -> wide(look)
      }
      is OneGraph -> graph(look)
      is BatteryLook -> battery(look)
      is AlertsLook -> alerts(look)
      is ProgramsLook -> programs(look)
      is ServicesLook -> services(look)
      is SpaceLook -> space(look)
      is NumberLook -> number(look)
      is Missing -> missing(look)
    }
  }
  // The tap on the time lies on top of all, also of the rows of a list.
  return widget.pieces + listOfNotNull(widget.readAgain)
}

/** Below this width the corner has two lines, and the widgets of one machine their small layout. */
private const val WIDE = 250f
private const val HIGH = 230f

/** From this height on, one machine has its graph and two values below it, and from LARGE on four. */
private const val MIDDLE = 290f
private const val QUARTER_MS = 900_000L

/** When less than this of a name would be left, something beside the time gives way. */
internal const val LEAST_NAME = 64f

/** Below 250 wide the sign that reads again, and then the one before the name, give way only here. */
private const val SHORTEST_NAME = 40f

/** Of the programs, the largest first. */
private val LAYERS = listOf(Ink.LAYER1, Ink.LAYER2, Ink.LAYER3, Ink.LAYER4, Ink.LAYER5)

internal fun severityInk(severity: String?) = when (severity) {
  "critical" -> Ink.CRITICAL
  "warning" -> Ink.WARNING
  else -> Ink.TEXT
}

internal fun severitySign(severity: String?) = when (severity) {
  "critical" -> Glyph.CRITICAL
  "warning" -> Glyph.WARNING
  else -> null
}

private val Value?.short get() = this?.let { it.number + it.unit } ?: "–"

internal class Layout(val width: Float, val height: Float, val type: Type) {
  val pieces = mutableListOf<Piece>()
  var pad = if (width < 150) 12f else 20f

  /** What a tap on the time reaches. */
  var readAgain: Piece? = null

  /** Where the sign that reads again ends: 19 before the edge. */
  private val edge get() = width - pad + 1

  val isNarrow get() = width < WIDE

  fun lineOf(style: Style) = style.line * type.scale(style)

  fun widthOf(text: String, style: Style, scale: Float = type.scale(style)) = type.width(text, style, scale)

  fun add(box: Box, draws: Draws, ink: Ink = Ink.TEXT, atEnd: Boolean = false) {
    if (box.w > 0 && box.h > 0) pieces += Piece(box, draws, ink, atEnd)
  }

  /** From `x` on, around the height `middle`, not wider than `most`. Returns the width it takes. */
  fun words(x: Float, middle: Float, text: String, style: Style, ink: Ink, most: Float, scale: Float = type.scale(style)): Float {
    val taken = min(widthOf(text, style, scale), most)
    if (text.isEmpty() || taken < 4) return 0f
    val line = style.line * scale
    add(Box(x, middle - line / 2, taken, line), Draws.Words(text, style, scale), ink)
    return taken
  }

  fun wordsAround(centre: Float, middle: Float, text: String, style: Style, ink: Ink, most: Float, scale: Float = type.scale(style)) {
    val taken = min(widthOf(text, style, scale), most)
    words(centre - taken / 2, middle, text, style, ink, most, scale)
  }

  /** Returns where it begins. */
  fun wordsEnding(right: Float, middle: Float, text: String, style: Style, ink: Ink, most: Float, scale: Float = type.scale(style)): Float {
    val taken = min(widthOf(text, style, scale), most)
    if (text.isEmpty() || taken < 4) return right
    val line = style.line * scale
    add(Box(right - taken, middle - line / 2, taken, line), Draws.Words(text, style, scale), ink, atEnd = true)
    return right - taken
  }

  fun sign(x: Float, middle: Float, size: Float, glyph: Glyph, ink: Ink, atEnd: Boolean = false) =
    add(Box(x, middle - size / 2, size, size), Draws.Sign(glyph), ink, atEnd)

  fun tap(box: Box, link: String, says: List<String?>) =
    add(box, Draws.Tap(link, says.filterNot { it.isNullOrEmpty() }.joinToString()))

  private fun timeWidth(time: String, scale: Float = type.scale(Style.TEXT)) =
    min(widthOf(time, Style.TEXT, scale), width / 2)

  /** How much the crossed sign, the time and the sign that reads again take together. */
  private fun cornerWidth(time: String, hasAway: Boolean, hasSign: Boolean, scale: Float = type.scale(Style.TEXT)) =
    timeWidth(time, scale) + (if (hasSign) 18 else 0) + if (hasAway) 22 else 0

  /** From 12 left of `left` to the edge, and never less than 48 wide, also without the sign. */
  private fun readsAgain(left: Float, age: Age, high: Float) {
    val from = max(0f, min(left - 12, width - 48))
    readAgain = Piece(Box(from, 0f, width - from, min(high, height)), Draws.Tap(Looks.READ_AGAIN, age.says), atEnd = true)
  }

  /**
   * The time in the upper right corner with the sign that reads again, and the crossed sign when it
   * is old. While it reads, "Reading" is there in their place. Returns where the room before them
   * ends.
   */
  fun corner(
    middle: Float,
    age: Age,
    time: String,
    hasAway: Boolean,
    hasSign: Boolean,
    high: Float,
    scale: Float = type.scale(Style.TEXT),
  ): Float {
    // What is there without "Reading" decides the room, so that nothing else moves while it reads.
    var left = edge - cornerWidth(time, hasAway, hasSign, scale)
    readsAgain(left, age, high)
    if (age.isReading) {
      left = min(left, wordsEnding(width - pad, middle, age.text, Style.TEXT, Ink.QUIET, width - 2 * pad, scale))
    } else {
      if (hasSign) sign(edge - 14, middle, 14f, Glyph.AGAIN, Ink.QUIET, atEnd = true)
      wordsEnding(if (hasSign) edge - 18 else edge, middle, time, Style.TEXT, Ink.QUIET, timeWidth(time, scale), scale)
    }
    if (hasAway && age.hasSign) sign(left, middle, 16f, Glyph.AWAY, Ink.QUIET, atEnd = true)
    return left - 6
  }

  /**
   * The first line below 250 wide: the name, and alone in the corner the sign that reads again. The
   * time stands at the end of a line below, see [under]. Only the end of the name gives way, until
   * hardly anything of it is left.
   */
  fun headAlone(title: String, ink: Ink, age: Age, glyph: Glyph? = null, glyphInk: Ink = ink, second: String = "") {
    var hasGlyph = glyph != null
    var hasSign = age.time.isNotEmpty()
    fun right() = if (hasSign) edge - 18 else width - pad
    val wanted = min(widthOf(title, Style.SECTION), SHORTEST_NAME)
    fun lacks() = right() - pad - (if (hasGlyph) 28 else 0) < wanted
    if (lacks()) hasSign = false
    if (lacks()) hasGlyph = false
    if (age.time.isNotEmpty()) readsAgain(edge - 14, age, max(52f, headEnds))
    // While it reads, the sign goes and its room stays.
    if (hasSign && !age.isReading) sign(edge - 14, headMiddle, 14f, Glyph.AGAIN, Ink.QUIET, atEnd = true)
    var x = pad
    if (glyph != null && hasGlyph) {
      sign(x, headMiddle, 22f, glyph, glyphInk)
      x += 28
    }
    val taken = words(x, headMiddle, title, Style.SECTION, ink, right() - x)
    // A unit that does not fit whole says nothing.
    if (second.isNotEmpty() && widthOf(second, Style.HEADLINE) <= right() - x - taken - 6) {
      words(x + taken + 6, headMiddle, second, Style.HEADLINE, Ink.QUIET, right() - x - taken - 6)
    }
  }

  /**
   * Below 250 wide: the time at the end of the line around `middle`, with the crossed sign when it is
   * old and the words do not say so. `wanted` is the room that the words at its left need. The crossed
   * sign gives way to them, then the clock of an older day. Returns where their room ends.
   */
  fun under(middle: Float, age: Age, wanted: Float, scale: Float = type.scale(Style.TEXT), isSaid: Boolean = false): Float {
    if (age.time.isEmpty()) return width - pad
    var time = age.time
    var hasAway = age.isOld && !isSaid
    fun start() = edge - cornerWidth(time, hasAway, hasSign = false, scale)
    if (start() - 6 - pad < wanted) hasAway = false
    if (start() - 6 - pad < wanted) time = age.day
    var left = start()
    if (age.isReading) {
      left = min(left, wordsEnding(width - pad, middle, age.text, Style.TEXT, Ink.QUIET, width - 2 * pad, scale))
    } else {
      wordsEnding(edge, middle, time, Style.TEXT, Ink.QUIET, timeWidth(time, scale), scale)
      if (hasAway) sign(left, middle, 16f, Glyph.AWAY, Ink.QUIET, atEnd = true)
    }
    return left - 6
  }

  /** How high the lines are that have the time below 250 wide. */
  private val underHigh get() = max(lineOf(Style.LINE), lineOf(Style.TEXT))

  /**
   * Below 250 wide, the second line of a widget of words: `name` at the left, the time at the right.
   * Returns where it ends.
   */
  fun secondLine(name: String, age: Age): Float {
    val top = headEnds + 3
    val high = max(22f, underHigh)
    val end = under(top + high / 2, age, min(widthOf(name, Style.LINE), LEAST_NAME))
    words(pad, top + high / 2, name, Style.LINE, Ink.QUIET, end - pad)
    return top + high
  }

  // With large text the time can be higher than the name beside it.
  private val headHigh get() = max(lineOf(Style.SECTION), lineOf(Style.TEXT))
  val headMiddle get() = 19 + headHigh / 2
  val headEnds get() = 19 + headHigh

  /**
   * The first line of a widget. `second` is cut when it has to be, or left out when `keepsWhole` and
   * there is no room for all of it.
   */
  fun head(
    title: String,
    ink: Ink,
    age: Age,
    style: Style = Style.SECTION,
    from: Float = pad,
    glyph: Glyph? = null,
    glyphInk: Ink = ink,
    second: String = "",
    keepsWhole: Boolean = false,
  ) {
    var hasGlyph = glyph != null
    var right = width - pad
    if (age.time.isNotEmpty()) {
      // Behind the word for a graph, the second one is the name of the machine.
      val isSecondName = second.isNotEmpty() && !keepsWhole
      val wanted = if (!isSecondName) min(widthOf(title, style), LEAST_NAME) else
        widthOf(title, style) + 6 + min(widthOf(second, Style.HEADLINE), LEAST_NAME)
      var time = age.time
      var hasAway = age.isOld
      var hasSign = true
      fun lacks() = edge - cornerWidth(time, hasAway, hasSign) - 6 - from - (if (hasGlyph) 28 else 0) < wanted
      // What gives way to the name, in this order. The time stays. Old values are grey all the same.
      if (lacks()) hasAway = false
      if (lacks()) hasGlyph = false
      if (lacks()) time = age.day
      if (lacks()) hasSign = false
      right = corner(headMiddle, age, time, hasAway, hasSign, high = max(52f, headEnds))
    }
    var x = from
    if (glyph != null && hasGlyph) {
      sign(x, headMiddle, 22f, glyph, glyphInk)
      x += 28
    }
    x += words(x, headMiddle, title, style, ink, right - x)
    val room = right - x - 6
    if (second.isEmpty()) return
    if (widthOf(second, Style.HEADLINE) <= room || !keepsWhole && room >= 24) {
      words(x + 6, headMiddle, second, Style.HEADLINE, Ink.QUIET, room)
    }
  }

  /** One graph. Below 250 wide the machine is the first line, and what it shows stands below the number. */
  fun graph(look: OneGraph) {
    if (isNarrow) return narrow(look.name, look.title, look.age, look.value, look.to, look.note)
    val ink = if (look.age.isOld) Ink.QUIET else Ink.TEXT
    // Where there is no room for both, the machine says more than the title: the unit says the rest.
    val both = width - 2 * pad - widthOf(look.title, Style.SECTION) - 6 -
      if (look.age.time.isEmpty()) 0f else widthOf(look.age.time, Style.TEXT) + 6
    val hasBoth = both >= min(40f, widthOf(look.name, Style.HEADLINE))
    head(if (hasBoth) look.title else look.name, ink, look.age, second = if (hasBoth) look.name else "")
    chart(look.age, look.value, look.to, look.note)
  }

  /** The number with what stands beside it, and below them the 24 hours, down to `foot`. */
  private fun chart(age: Age, value: Value?, to: Long, note: String = "", foot: Float = height) {
    val ink = if (age.isOld) Ink.QUIET else Ink.TEXT
    val top = headEnds - 1
    val isPercent = value?.unit == "%"
    val number = if (value == null) "–" else if (isPercent) value.short else value.number
    val unit = if (value == null) note else if (isPercent) "" else value.unit
    val beside = value?.beside.orEmpty()
    // Two curves: the last word of each has the colour of its curve.
    val isTwo = value?.curves?.size == 2 && !age.isOld
    // The number shrinks when the widget is low, so that a graph stays, or when it is narrow.
    var scale = min(type.scale(Style.NUMBER), (foot - top - 30) / Style.NUMBER.line).coerceAtLeast(0.5f)
    val x = pad - 2
    val unitRoom = if (unit.isEmpty()) 0f else widthOf(unit, Style.SECTION) + 8
    val wanted = widthOf(number, Style.NUMBER, scale)
    val room = width - x - pad
    if (wanted + unitRoom > room) scale *= max(0.5f, (room - unitRoom) / wanted)
    val line = Style.NUMBER.line * scale
    var end = x + words(x, top + line / 2, number, Style.NUMBER, ink, room, scale)
    // The smaller words stand on the same line as the number, and are never higher than it.
    val small = min(type.scale(Style.SECTION), line / Style.SECTION.line)
    val middle = top + Style.NUMBER.baseline(scale) - Style.SECTION.baseline(small) + Style.SECTION.line * small / 2
    var bottom = top + line
    if (unit.isNotEmpty()) end += 8 + tinted(end + 8, middle, unit, if (isTwo) Ink.ACCENT else null, width - pad - end - 8, small)
    if (beside.isNotEmpty()) {
      val taken = widthOf(beside, Style.SECTION, small)
      val second = if (isTwo) Ink.SECOND else null
      if (taken <= width - pad - end - 8) {
        tinted(width - pad - taken, middle, beside, second, taken, small, atEnd = true)
      } else if (foot - bottom - lineOf(Style.SECTION) >= 30) {
        // Below the unit too, which can reach lower than the number.
        if (unit.isNotEmpty()) bottom = max(bottom, middle + Style.SECTION.line * small / 2)
        tinted(pad, bottom + lineOf(Style.SECTION) / 2 - 2, beside, second, width - 2 * pad)
        bottom += lineOf(Style.SECTION) - 2
      }
    }
    graphOf(value, to, age.isOld, bottom - 6, foot)
  }

  private fun graphOf(value: Value?, to: Long, isOld: Boolean, top: Float, foot: Float) {
    if (value == null || foot - top < 24) return
    val box = Box(0f, top, width, foot - top)
    // Old values are one grey curve, as in the design.
    if (value.layers.isEmpty() || isOld) curves(value, to, isOld, box, under = 14f, over = 8f) else layers(value, to, box)
  }

  /** The line below the large number of a widget below 250 wide. `shrink` is for large text. */
  class Under(val middle: Float, val ends: Float, val shrink: Float)

  /** Below 250 wide: the large number, and room for the line with the time below it. */
  fun largeNumber(number: String, unit: String, ink: Ink, isTwo: Boolean = false): Under {
    val top = headEnds + 3
    val shrink = ((height - top - 27) / underHigh).coerceIn(0.5f, 1f)
    val high = underHigh * shrink
    var scale = min(type.scale(Style.NUMBER), (height - top - high - 4) / Style.NUMBER.line).coerceAtLeast(0.45f)
    val x = pad - 2
    val unitRoom = if (unit.isEmpty()) 0f else widthOf(unit, Style.SECTION) + 8
    val wanted = widthOf(number, Style.NUMBER, scale)
    val room = width - x - pad
    if (wanted + unitRoom > room) scale *= max(0.5f, (room - unitRoom) / wanted)
    val line = Style.NUMBER.line * scale
    val end = x + words(x, top + line / 2, number, Style.NUMBER, ink, width - x - 4, scale)
    if (unit.isNotEmpty()) {
      // Never lower than the number: the line with the time comes right below.
      val small = min(type.scale(Style.SECTION), line / 30)
      val middle = top + Style.NUMBER.baseline(scale) - Style.SECTION.baseline(small) + Style.SECTION.line * small / 2
      tinted(end + 8, middle, unit, if (isTwo) Ink.ACCENT else null, width - pad - end - 8, small)
    }
    val below = top + line - 2
    return Under(below + high / 2, below + high, shrink)
  }

  /**
   * The words at the left below the number, and the time at their right. `least` is how much of them
   * has to stay before something beside the time gives way.
   */
  fun belowNumber(line: Under, words: String, age: Age, isSaid: Boolean = false, least: Float = Float.MAX_VALUE) {
    val scale = type.scale(Style.LINE) * line.shrink
    val wanted = min(widthOf(words, Style.LINE, scale), least)
    val end = under(line.middle, age, wanted, type.scale(Style.TEXT) * line.shrink, isSaid)
    words(pad, line.middle, words, Style.LINE, Ink.QUIET, end - pad, scale)
  }

  /** CPU of one machine, or one graph, below 250 wide. */
  fun narrow(name: String, what: String, age: Age, value: Value?, to: Long, note: String = "") {
    val ink = if (age.isOld) Ink.QUIET else Ink.TEXT
    headAlone(name, ink, age)
    val isPercent = value?.unit == "%"
    val number = if (value == null) "–" else if (isPercent) value.short else value.number
    // Why there is no value stands below, or beside the dash where the widget is too low for that.
    val isBelow = height - (headEnds + 1 + lineOf(Style.NUMBER) + underHigh) >= lineOf(Style.LINE)
    val unit = if (value == null) (if (isBelow) "" else note) else if (isPercent) "" else value.unit
    val line = largeNumber(number, unit, ink, isTwo = value?.curves?.size == 2 && !age.isOld)
    belowNumber(line, what, age)
    if (value == null && isBelow && note.isNotEmpty()) {
      words(pad, line.ends + lineOf(Style.LINE) / 2, note, Style.LINE, Ink.QUIET, width - 2 * pad)
    }
    graphOf(value, to, age.isOld, line.ends - 2, height)
  }

  /** `MB/s down` or `1.9 up` in grey, the last word in the colour `last` when there is one. */
  fun tinted(x: Float, middle: Float, text: String, last: Ink?, most: Float, scale: Float = type.scale(Style.SECTION), atEnd: Boolean = false): Float {
    val cut = text.lastIndexOf(' ') + 1
    val from = pieces.size
    val taken = if (last == null || cut == 0 || widthOf(text, Style.SECTION, scale) > most) {
      words(x, middle, text, Style.SECTION, Ink.QUIET, most, scale)
    } else {
      val first = words(x, middle, text.substring(0, cut), Style.SECTION, Ink.QUIET, most, scale)
      first + words(x + first, middle, text.substring(cut), Style.SECTION, last, most - first, scale)
    }
    if (atEnd) for (index in from until pieces.size) pieces[index] = pieces[index].copy(atEnd = true)
    return taken
  }

  /** The 24 hours before `to`, in `box`. The value 0 stands `under` above its foot. */
  private fun dots(curve: List<Point>, to: Long, box: Box, top: Float, under: Float, over: Float): List<Dot> {
    val from = to - Pictures.DAY_MS
    val foot = box.h - under
    return curve.map {
      Dot(
        (it.time - from) / Pictures.DAY_MS.toFloat() * box.w,
        foot - (it.value / top).coerceIn(0f, 1f) * (foot - over),
      )
    }
  }

  private fun partsOf(curve: List<Point>, to: Long) = Pictures.parts(curve.filter { it.time in to - Pictures.DAY_MS..to })

  fun curves(value: Value, to: Long, isOld: Boolean, box: Box, under: Float, over: Float, stroke: Float = 2.5f, atEnd: Boolean = false) {
    val top = max(value.top ?: value.curves.flatten().maxOfOrNull { it.value } ?: return, 1f)
    // The second curve lies below the first, which alone has an area.
    for (index in value.curves.indices.reversed()) {
      val parts = partsOf(value.curves[index], to).map { dots(it, to, box, top, under, over) }
      if (parts.isEmpty()) continue
      val ink = if (isOld) Ink.OLD else if (index == 0) Ink.ACCENT else Ink.SECOND
      val fade = if (index > 0) 0f else if (isOld) 0.2f else 0.3f
      add(box, Draws.Curve(parts, stroke, fade), ink, atEnd)
    }
  }

  /**
   * The memory: what each program has, the largest one on top, and everything else at the foot. Each
   * layer is drawn down to the foot and the next one covers it, so there is no slit between two.
   */
  private fun layers(value: Value, to: Long, box: Box) {
    val whole = value.curves.first()
    val heights = listOf(whole) + value.layers.map { layer -> whole.zip(layer) { point, high -> Point(point.time, high) } }
    val drawn = heights.map { curve ->
      // A point is the average from its time on, so the last one lasts until the next would come.
      val end = curve.lastOrNull()?.let { Point(min(to, it.time + QUARTER_MS), it.value) }
      partsOf(curve + listOfNotNull(end), to).map { dots(it, to, box, value.top ?: 100f, under = 0f, over = 8f) }
    }
    for ((index, parts) in drawn.withIndex()) {
      // Only as high as it reaches, because Android limits the memory for the pictures of a widget.
      val top = parts.flatten().minOfOrNull { it.y } ?: continue
      val ink = if (index == drawn.lastIndex) Ink.LAYER_REST else LAYERS[min(index, LAYERS.lastIndex)]
      val lower = parts.map { part -> part.map { Dot(it.x, it.y - top) } }
      add(Box(box.x, box.y + top, box.w, box.h - top), Draws.Area(lower), ink)
    }
    val lines = drawn.drop(1).flatten()
    if (lines.isNotEmpty()) add(box, Draws.Curve(lines, 1.5f, 0f), Ink.SHEET)
  }

  fun battery(look: BatteryLook) {
    val value = look.value
    val isOld = look.age.isOld
    val isCharging = value?.isCharging == true && !isOld
    val ink = if (isOld) Ink.QUIET else Ink.TEXT
    val glyph = if (isCharging) Glyph.CHARGING else Glyph.BATTERY
    val glyphInk = if (isCharging) Ink.CHARGING else ink
    val graphTop: Float
    if (isNarrow) {
      headAlone(look.name, ink, look.age, glyph, glyphInk)
      val line = largeNumber(value.short, "", ink)
      // Shorter words where the long ones do not stand beside the time.
      val room = edge - timeWidth(look.age.time, type.scale(Style.TEXT) * line.shrink) - 6 - pad
      val isWhole = widthOf(look.second, Style.LINE, type.scale(Style.LINE) * line.shrink) <= room
      val said = if (isWhole) look.second else look.short
      // `Not reachable` says what the crossed sign says.
      belowNumber(line, said, look.age, isSaid = isOld && said.isNotEmpty())
      graphTop = line.ends - 2
    } else {
      head(look.name, ink, look.age, glyph = glyph, glyphInk = glyphInk)
      val top = headEnds + 1
      // Low and large text: the line below the number shrinks too.
      val large = min(type.scale(Style.LINE), (height - top - 27) / Style.LINE.line)
      val secondLine = if (look.second.isEmpty()) 0f else Style.LINE.line * large
      var scale = min(type.scale(Style.NUMBER), (height - top - secondLine - 8) / Style.NUMBER.line).coerceAtLeast(0.45f)
      val x = pad - 2
      val wanted = widthOf(value.short, Style.NUMBER, scale)
      if (wanted > width - x - pad) scale *= (width - x - pad) / wanted
      val line = Style.NUMBER.line * scale
      words(x, top + line / 2, value.short, Style.NUMBER, ink, width - x - 4, scale)
      words(pad, top + line + secondLine / 2, look.second, Style.LINE, Ink.QUIET, width - 2 * pad, large)
      graphTop = top + line + secondLine - 2
    }
    if (value != null && height - graphTop >= 24) charge(value, look.to, isOld, Box(0f, graphTop, width, height - graphTop))
  }

  /** The battery: green where it charged, and a moon where there is nothing because it slept. */
  private fun charge(value: Value, to: Long, isOld: Boolean, box: Box) {
    val parts = partsOf(value.curves.firstOrNull() ?: return, to)
    if (parts.isEmpty()) return
    fun dots(part: List<Point>) = dots(part, to, box, value.top ?: 100f, under = 0f, over = 4f)
    val used = mutableListOf<List<Point>>()
    val charged = mutableListOf<List<Point>>()
    for (part in parts) {
      var start = 0
      fun rises(index: Int) = !isOld && part[index + 1].value > part[index].value
      for (index in 1 until part.size) {
        if (index == part.size - 1 || rises(index) != rises(index - 1)) {
          (if (rises(index - 1)) charged else used) += part.subList(start, index + 1)
          start = index
        }
      }
      if (part.size == 1) used += part
    }
    if (used.isNotEmpty()) {
      add(box, Draws.Curve(used.map(::dots), 2.5f, if (isOld) 0.2f else 0.3f), if (isOld) Ink.OLD else Ink.ACCENT)
    }
    if (charged.isNotEmpty()) add(box, Draws.Curve(charged.map(::dots), 2.5f, 0.34f), Ink.CHARGING)
    // Between two parts, and after the last one.
    val gaps = parts.zipWithNext { a, b -> dots(a).last().x to dots(b).first().x }.toMutableList()
    if (to - parts.last().last().time > Pictures.GAP_MS) gaps += dots(parts.last()).last().x to box.w
    for ((from, until) in gaps) {
      if (until - from < 24) continue
      sign((from + until) / 2 - 7, box.y + box.h * 31 / 70 + 7, 14f, Glyph.ASLEEP, Ink.FAINT)
    }
  }

  fun alerts(look: AlertsLook) {
    val age = look.age
    val isOld = age.isOld
    val ink = if (isOld) Ink.QUIET else severityInk(look.severity)
    val glyph = if (isOld) Glyph.AWAY else severitySign(look.severity) ?: Glyph.FINE
    val title = max(lineOf(Style.SECTION), lineOf(Style.TEXT))
    val row = lineOf(Style.ROW)
    // With the strip, as in the design 92 high.
    val whole = 19 + title + 3 + row + 24
    val hasStrip = height >= whole - 5
    val hasSecond = hasStrip || height >= title + row + 8
    val top = if (hasStrip) 19f else max(0f, (height - title - if (hasSecond) row else 0f) / 2)
    val middle = top + title / 2
    val second = top + title + row / 2 + if (hasStrip) 3 + max(0f, height - whole) / 2 else 0f
    val isTiny = width < 150 && !hasSecond
    if (isTiny) pad = 8f
    // Narrow: the sign alone in the corner, and the time at the end of the second line. So it is too
    // where large text leaves no room for the count beside them. With one line only, the time stays
    // beside the count and the sign goes.
    val isTwoLines = hasSecond && (isNarrow ||
      widthOf(look.title, Style.SECTION) > edge - cornerWidth(age.time, hasAway = false, hasSign = true) - 6 - pad - 28)
    var x = pad
    if (width >= 150 || hasSecond) {
      sign(x, middle, 22f, glyph, ink)
      x += 28
    }
    var end = width - pad
    var secondEnd = width - pad
    if (age.time.isNotEmpty()) {
      val hasSign = hasSecond && !isTwoLines
      // The words beside the time: the clock of an older day makes room for them.
      val wanted = min(if (isTwoLines) widthOf(look.second, Style.ROW) else widthOf(look.title, Style.SECTION), LEAST_NAME)
      val room = edge - cornerWidth(age.time, false, hasSign) - 6 - if (isTwoLines) pad else x
      val time = if (room < wanted) age.day else age.time
      val after = corner(if (isTwoLines) second else middle, age, time, hasAway = false, hasSign, high = 72f)
      if (!isTwoLines) {
        end = after
      } else {
        secondEnd = after
        // The sign gives way to the count. Its room stays while it reads.
        if (edge - 25 - x >= min(widthOf(look.title, Style.SECTION), LEAST_NAME)) {
          end = edge - 25
          if (!age.isReading) sign(edge - 14, middle, 14f, Glyph.AGAIN, Ink.QUIET, atEnd = true)
        }
      }
    }
    val fit = if (isTiny) ((end - x) / widthOf(look.title, Style.SECTION)).coerceIn(0.75f, 1f) else 1f
    words(x, middle, look.title, Style.SECTION, ink, end - x, type.scale(Style.SECTION) * fit)
    if (hasSecond) words(pad, second, look.second, Style.ROW, if (isOld) Ink.QUIET else Ink.TEXT, secondEnd - pad)
    if (hasStrip) strip(look, Box(pad, height - 15, width - 2 * pad, 6f))
  }

  /** When rules fired in the last 24 hours. The critical ones lie above all others. */
  private fun strip(look: AlertsLook, box: Box) {
    add(box, Draws.Shapes(listOf(Box(0f, 0f, box.w, box.h)), 0f, box.h / 2), Ink.TRACK)
    val from = look.to - Pictures.DAY_MS
    for ((isCritical, spans) in look.spans.groupBy { it.severity == "critical" }.toSortedMap()) {
      val shapes = spans.map { span ->
        val left = ((span.from - from) / Pictures.DAY_MS.toFloat() * box.w).coerceIn(0f, box.w - 2)
        val right = (((span.to ?: look.to) - from) / Pictures.DAY_MS.toFloat() * box.w).coerceIn(left + 2, box.w)
        Box(left, 0f, right - left, box.h)
      }
      val ink = if (look.age.isOld) Ink.OLD else if (isCritical) Ink.CRITICAL else Ink.WARNING_FILL
      add(box, Draws.Shapes(shapes, 0f, box.h / 2), ink)
    }
  }

  private fun ring(box: Box, percent: Float?, ink: Ink) {
    val stroke = max(box.w / 14, 2f)
    add(box, Draws.Arc(360f, stroke), Ink.TRACK)
    if (percent != null) add(box, Draws.Arc(percent.coerceIn(0f, 100f) * 3.6f, stroke), ink)
  }

  /** In the middle of a ring whose value is not known. */
  private fun dash(ring: Box) {
    val w = max(ring.w / 7, 5f)
    val box = Box(ring.x + (ring.w - w) / 2, ring.y + ring.h / 2 - w / 8, w, w / 4)
    add(box, Draws.Shapes(listOf(Box(0f, 0f, box.w, box.h)), box.h / 2, box.h / 2), Ink.FAINT)
  }

  /** All machines, one below the other. */
  fun list(look: AllMachines) {
    head(look.title, Ink.QUIET, look.age, style = Style.TEXT)
    val top = 21 + lineOf(Style.TEXT)
    val available = height - 8 - top
    val words = lineOf(Style.SECTION)
    val alertHigh = max(58f, words + 1 + lineOf(Style.ROW) + 11)
    val plainHigh = max(42f, words + 18)
    val heights = look.rows.map { if (it.alert != null) alertHigh else plainHigh }
    fun left(shown: Int) = look.more + look.rows.size - shown
    val moreHigh = lineOf(Style.TEXT) + 12
    fun used(shown: Int) = heights.take(shown).sum() + if (left(shown) > 0) moreHigh else 0f
    var shown = look.rows.size
    while (shown > 1 && used(shown) > available) shown--
    val more = left(shown)
    val items = shown + if (more > 0) 1 else 0
    val gap = if (items > 1) ((available - used(shown)) / (items - 1)).coerceIn(0f, 12f) else 0f
    var y = top
    for (index in 0 until shown) {
      row(look, look.rows[index], y, heights[index])
      y += heights[index] + gap
    }
    if (more > 0) words(74f, y + moreHigh / 2, "$more more", Style.TEXT, Ink.QUIET, width - 94)
  }

  private fun row(look: AllMachines, row: AllMachines.Row, y: Float, high: Float) {
    val ink = if (row.isOld) Ink.QUIET else Ink.TEXT
    val d = if (row.alert != null) 44f else 32f
    val circle = Box(18 + (44 - d) / 2, y + (high - d) / 2, d, d)
    ring(circle, row.cpu?.percent, if (row.isOld) Ink.OLD else Ink.ACCENT)
    if (row.cpu?.percent == null) dash(circle)

    val x = 74f
    var right = width - 20
    val nameLine = lineOf(Style.SECTION)
    val nameMiddle: Float
    if (row.alert != null) {
      val ruleLine = lineOf(Style.ROW)
      val top = y + (high - nameLine - 1 - ruleLine) / 2
      nameMiddle = top + nameLine / 2
      val ruleMiddle = top + nameLine + 1 + ruleLine / 2
      val ruleInk = if (row.isOld) Ink.QUIET else severityInk(row.alert.severity)
      sign(x, ruleMiddle, 18f, severitySign(row.alert.severity) ?: Glyph.WARNING, ruleInk)
      words(x + 24, ruleMiddle, row.alert.message, Style.ROW, ruleInk, right - x - 24)
    } else {
      nameMiddle = y + high / 2
      val curve = row.cpu?.curves?.firstOrNull().orEmpty()
      if (row.note.isNotEmpty()) {
        right = wordsEnding(right, nameMiddle, row.note, Style.TEXT, Ink.QUIET, width / 2) - 12
      } else if (width >= 300 && curve.isNotEmpty()) {
        right -= 72
        val box = Box(right, y + (high - 28) / 2, 72f, 28f)
        curves(row.cpu!!, look.to, row.isOld, box, under = 1f, over = 1f, stroke = 1.75f, atEnd = true)
        right -= 12
      }
    }
    val cpu = if (row.note.isEmpty()) row.cpu.short else ""
    val cpuRoom = if (cpu.isEmpty()) 0f else widthOf(cpu, Style.HEADLINE) + 7
    val name = words(x, nameMiddle, row.name, Style.SECTION, ink, right - x - cpuRoom)
    words(x + name + 7, nameMiddle, cpu, Style.HEADLINE, Ink.QUIET, right - x - name - 7)
    val said = row.cpu?.let { "CPU ${it.short}" }
    tap(Box(0f, y, width, high), row.link, listOf(row.name, said, row.alert?.message, row.note))
  }

  /** All machines in the size of 4 by 2: the worst rule as the headline, and a ring each. */
  fun rings(look: AllMachines) {
    val isOld = look.age.isOld
    val glyph = severitySign(look.severity) ?: if (isOld) null else Glyph.FINE
    val headline = if (isOld) Ink.QUIET else severityInk(look.severity)
    head(look.headline, headline, look.age, glyph = glyph)
    tap(Box(0f, 0f, min(width - 100, readAgain?.box?.x ?: width), headEnds), look.headlineLink, listOf(look.headline, look.second))

    val name = lineOf(Style.MEDIUM)
    val all = look.rows.size + if (look.more > 0) 1 else 0
    val usable = width - 28
    val fit = max(1, (usable / 48).toInt())
    val shown = if (all > fit) fit - 1 else look.rows.size
    val more = look.more + look.rows.size - shown
    val items = shown + if (more > 0) 1 else 0
    // Placed as if all five were there, so that few machines stand together at the left.
    val slots = max(items, min(Looks.MOST_ROWS, fit))
    val column = min(66f, usable / slots)
    var d = min(56f, column - 4)
    var top = height - 22 - d - 6 - name
    var hasName = true
    var hasSecond = top >= headEnds + 1 + lineOf(Style.TEXT)
    val least = headEnds + 3
    if (top < least) {
      top = least
      hasSecond = false
      d = min(d, height - top - 6 - name - 8)
      if (d < 32) {
        hasName = false
        d = minOf(56f, column - 4, height - top - 8)
      }
    }
    if (hasSecond) {
      val x = pad + if (glyph != null) 28 else 0
      words(x, headEnds + 1 + lineOf(Style.TEXT) / 2, look.second, Style.TEXT, Ink.QUIET, width - pad - x)
    }
    if (d < 24) return
    for (index in 0 until items) {
      val left = if (slots > 1) 14 + index * (usable - column) / (slots - 1) else (width - column) / 2
      val centre = left + column / 2
      val circle = Box(centre - d / 2, top, d, d)
      val row = if (index < shown) look.rows[index] else null
      val ink = if (row == null || row.isOld) Ink.QUIET else Ink.TEXT
      ring(circle, row?.cpu?.percent, if (row?.isOld == true) Ink.OLD else Ink.ACCENT)
      val number = if (row == null) "+$more" else row.cpu?.number
      if (number == null) dash(circle) else {
        wordsAround(centre, top + d / 2, number, Style.CIRCLE, ink, d - 6, min(type.scale(Style.CIRCLE), d / 48) * d / 56)
      }
      val glyphOfRow = severitySign(row?.alert?.severity)
      if (glyphOfRow != null && !isOld) {
        val disc = Box(circle.x - 4, top - 4, 24f, 24f)
        add(disc, Draws.Shapes(listOf(Box(0f, 0f, 24f, 24f)), 12f, 12f), Ink.SHEET)
        sign(disc.x + 3, disc.y + 12, 18f, glyphOfRow, if (row!!.isOld) Ink.QUIET else severityInk(row.alert?.severity))
      }
      if (hasName) wordsAround(centre, top + d + 6 + name / 2, row?.name ?: "more", Style.MEDIUM, ink, column)
      if (row != null) {
        val said = row.cpu?.let { "CPU ${it.short}" }
        tap(Box(left, top - 4, column, height - top + 4), row.link, listOf(row.name, said, row.alert?.message, row.note))
      }
    }
  }

  /** One machine in the size of 4 by 2: CPU as the ring, memory and the fullest disk beside it. */
  fun wide(look: OneMachine) {
    val isOld = look.age.isOld
    val ink = if (isOld) Ink.QUIET else Ink.TEXT
    val gap = if (width >= 340) 26f else 16f
    val end = if (width >= 340) 20f else 16f
    val need = max(120f, widthOf("Memory", Style.HEADLINE) + 6 + widthOf("100%", Style.FIGURE))
    val d = minOf(136f, height - 40, width - 22 - gap - end - need).coerceAtLeast(64f)
    val circle = Box(22f, (height - d) / 2, d, d)
    val x = circle.right + gap
    head(look.name, ink, look.age, from = x)

    ring(circle, look.cpu?.percent, if (isOld) Ink.OLD else Ink.ACCENT)
    val centre = circle.x + d / 2
    val number = look.cpu?.number
    val up = max(0f, 110 - d) / 12
    if (number == null) dash(circle) else wordsAround(centre, height / 2 - up, number, Style.CIRCLE, ink, d - 12, d / 56)
    val label = min(type.scale(Style.HEADLINE), d / 110).coerceAtLeast(0.6f)
    wordsAround(centre, circle.y + d * 100 / 136, "CPU", Style.HEADLINE, Ink.QUIET, d, label)

    var large = type.scale(Style.FIGURE)
    var words = Style.FIGURE.line * large
    var between = 14f
    var bar = 10f
    fun total() = 2 * (words + bar) + between
    if (headEnds + total() > height - 8) between = 4f
    if (headEnds + total() > height - 8) bar = 0f
    if (headEnds + total() > height - 8) {
      // Low and large text: the figures shrink rather than leave the widget.
      large = (height - 8 - headEnds - between) / 2 / Style.FIGURE.line
      words = Style.FIGURE.line * large
    }
    val lowest = max(headEnds - 1, height - 8 - total())
    var y = ((height - total()) * 62 / 98).coerceIn(headEnds - 1, lowest)
    val right = width - end

    fun value(name: String, text: String, percent: Float?, severity: String?) {
      val middle = y + words / 2
      val valueInk = if (isOld) Ink.QUIET else severityInk(severity)
      var left = wordsEnding(right, middle, text, Style.FIGURE, valueInk, right - x, large)
      val glyph = severitySign(severity)
      if (glyph != null && !isOld) {
        left -= 24
        sign(left, middle, 18f, glyph, valueInk, atEnd = true)
      }
      words(x, middle, name, Style.HEADLINE, Ink.QUIET, left - x - 6, min(type.scale(Style.HEADLINE), words / Style.HEADLINE.line))
      if (bar > 0) gauge(Box(x, y + words + 4, right - x, 6f), percent, severity, isOld)
      y += words + bar + between
    }
    // The memory is in GB everywhere else.
    val memory = look.memory?.percent
    value("Memory", memory?.let { "${it.roundToInt()}%" } ?: "–", memory, null)
    value("Disk", look.disk.short, look.disk?.percent, look.diskSeverity)
  }

  /** How full something is, in the colour of its rule while that fires. */
  fun gauge(box: Box, percent: Float?, severity: String?, isOld: Boolean) {
    add(box, Draws.Shapes(listOf(Box(0f, 0f, box.w, box.h)), 3f, 3f), Ink.TRACK)
    if (percent == null || percent <= 0) return
    val fill = if (isOld) Ink.OLD else when (severity) {
      "critical" -> Ink.CRITICAL
      "warning" -> Ink.WARNING_FILL
      else -> Ink.ACCENT
    }
    val taken = (percent.coerceAtMost(100f) / 100 * box.w).coerceAtLeast(box.h)
    add(box, Draws.Shapes(listOf(Box(0f, 0f, taken, box.h)), 3f, 3f), fill)
  }

  /** One machine from 290 high: CPU with its day, and two or four of the other values below. */
  fun tall(look: OneMachine) {
    val isOld = look.age.isOld
    head(look.name, if (isOld) Ink.QUIET else Ink.TEXT, look.age, second = "CPU", keepsWhole = true)
    val title = lineOf(Style.HEADLINE)
    val value = lineOf(Style.FIGURE)
    val cell = max(80f, title + value + 4)
    val rows = if (height >= OneMachine.LARGE) 2 else 1
    val from = height - 12 - rows * cell - (rows - 1) * 16
    chart(look.age, look.cpu, look.to, foot = from - 12)

    val column = (width - 2 * pad - 12) / 2
    for ((index, figure) in look.figures.take(rows * 2).withIndex()) {
      val x = pad + (index % 2) * (column + 12)
      val y = from + (index / 2) * (cell + 16)
      val top = y + (cell - title - value) / 2
      words(x, top + title / 2, figure.title, Style.HEADLINE, Ink.QUIET, column)
      val middle = top + title + value / 2
      val severity = if (isOld) null else figure.severity
      val ink = if (isOld) Ink.QUIET else severityInk(severity)
      var end = x + words(x, middle, figure.number, Style.FIGURE, ink, column)
      val glyph = severitySign(severity)
      if (glyph != null && end + 24 <= x + column) {
        sign(end + 6, middle, 18f, glyph, ink)
        end += 24
      }
      words(end + 6, middle, figure.beside, Style.TEXT, Ink.QUIET, x + column - end - 6)
      tap(Box(x, y, column, cell), figure.link, listOf(figure.title, figure.number, figure.beside))
    }
  }

  /**
   * No machine, or none chosen: the logo and what is missing, in short words where the long ones do
   * not stand in it.
   */
  fun missing(look: Missing) {
    val room = width - 2 * pad
    fun wrap(text: String): List<String> {
      val lines = mutableListOf<String>()
      for (word in text.split(' ')) {
        val longer = lines.lastOrNull()?.let { "$it $word" }
        if (longer != null && widthOf(longer, Style.MEDIUM) <= room) lines[lines.lastIndex] = longer else lines += word
      }
      return lines
    }
    val line = lineOf(Style.MEDIUM)
    val long = wrap(look.text)
    val isLong = long.size == 1 && widthOf(look.text, Style.MEDIUM) <= room ||
      width >= 150 && long.size <= 3 && 32 + long.size * line + 16 <= height &&
      long.all { widthOf(it, Style.MEDIUM) <= room }
    val lines = if (isLong) long else wrap(look.short)
    val shown = lines.take(max(1, min(3, ((height - 4) / line).toInt())))
    val hasLogo = height >= 32 + shown.size * line + 16
    var y = (height - shown.size * line - if (hasLogo) 32 else 0) / 2
    if (hasLogo) {
      sign(width / 2 - 12, y + 12, 24f, Glyph.LOGO, Ink.ACCENT)
      y += 32
    }
    for (one in shown) {
      wordsAround(width / 2, y + line / 2, one, Style.MEDIUM, Ink.QUIET, room)
      y += line
    }
  }
}
