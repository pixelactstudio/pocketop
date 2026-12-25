package app.pocketop.phone.widgets

import app.pocketop.phone.widgets.WidgetData.Mark
import kotlin.math.max
import kotlin.math.min

// Where everything stands in the widgets Programs, Services, Disk space and One number, as
// Layouts.kt has it for the others.

/** Rows of a wide widget are 48 high, and less, down to 44, only where one more then fits. */
private const val ROW_HIGH = 48f
private const val LEAST_ROW = 44f

/** From this width on, one number has its three words at the left and the time beside the first. */
private const val NUMBER_WIDE = 160f

/** How many rows of a wide widget fit below `top`, and how high each is. Higher widgets get more, not larger ones. */
private fun Layout.rowsBelow(top: Float): Pair<Int, Float> {
  val least = max(LEAST_ROW, lineOf(Style.ROW) + 6)
  val space = height - top
  val count = max(1, (space / least).toInt())
  return count to min(max(ROW_HIGH, least), space / count)
}

/** The mark of a program or service on its plate of 28. */
private fun Layout.mark(x: Float, middle: Float, mark: Mark?) {
  if (mark == null) return
  add(Box(x, middle - 14, 28f, 28f), Draws.Shapes(listOf(Box(0f, 0f, 28f, 28f)), 8f, 8f), Ink.RAISED)
  val size = if (mark.isFilled) 18f else 16f
  add(Box(x + 14 - size / 2, middle - size / 2, size, size), Draws.Logo(mark), if (mark.isFilled) Ink.MARK else Ink.QUIET)
}

/** In place of the rows of a wide widget, such as `Not read yet`. */
private fun Layout.instead(text: String) =
  words(pad, headEnds + 4 + lineOf(Style.LINE) / 2, text, Style.LINE, Ink.QUIET, width - 2 * pad)

internal fun Layout.programs(look: ProgramsLook) {
  val ink = if (look.age.isOld) Ink.QUIET else Ink.TEXT
  if (isNarrow) return smallPrograms(look, ink)
  head(look.title, ink, look.age, second = look.name)
  instead(look.text)
  val top = headEnds + 5
  val (count, high) = rowsBelow(top)
  for ((index, row) in look.rows.take(count).withIndex()) {
    val y = top + index * high
    val middle = y + high / 2
    mark(pad, middle, row.mark)
    val from = pad + 28 + 12
    val left = wordsEnding(width - pad, middle, row.value, Style.VALUE, ink, width - pad - from)
    words(from, middle, row.name, Style.ROW, ink, left - from - 12)
    tap(Box(0f, y, width, high), row.link, listOf(row.name, row.value))
  }
}

/** Without marks and units, and without rows to tap: a tap opens the page Processes. */
private fun Layout.smallPrograms(look: ProgramsLook, ink: Ink) {
  headAlone(look.short, ink, look.age, second = look.unit)
  // Never read: what is missing stands in place of the machine.
  val isNever = look.age.time.isEmpty() && look.text.isNotEmpty()
  val below = secondLine(if (isNever) look.text else look.name, look.age)
  val high = max(34f, lineOf(Style.ROW) + 4)
  val count = max(0, ((height - below - 4) / high).toInt())
  var y = below + min(6f, max(0f, height - below - count * high))
  if (!isNever && look.text.isNotEmpty() && below + 6 + lineOf(Style.LINE) <= height) {
    words(pad, below + 6 + lineOf(Style.LINE) / 2, look.text, Style.LINE, Ink.QUIET, width - 2 * pad)
  }
  for (row in look.rows.take(count)) {
    val middle = y + high / 2
    val left = wordsEnding(width - pad, middle, row.short, Style.VALUE, ink, width - 2 * pad)
    words(pad, middle, row.name, Style.ROW, ink, left - pad - 8)
    y += high
  }
}

/** The sign of what does not run. */
private fun stateSign(state: String) = if (state == "failed") Glyph.CRITICAL else Glyph.STOPPED

/** Only what failed has a colour. */
private fun stateInk(item: ServicesLook.Item, isOld: Boolean) = when {
  isOld || item.state == "unknown" -> Ink.QUIET
  item.state == "failed" -> Ink.CRITICAL
  else -> Ink.TEXT
}

internal fun Layout.services(look: ServicesLook) {
  val isOld = look.age.isOld
  val first = look.first
  val ink = if (first != null) stateInk(first, isOld) else if (isOld) Ink.QUIET else Ink.TEXT
  val glyph = first?.let { stateSign(it.state) }
  if (isNarrow) return smallServices(look, ink, glyph)
  head(look.title, ink, look.age, glyph = glyph, second = look.name)
  instead(look.text)

  val top = headEnds + 5
  val (lines, high) = rowsBelow(top)
  val fit = lines * 2
  val shown = if (look.rest.size <= fit) look.rest.size else fit - 1
  val column = (width - 2 * pad - 12) / 2
  fun cell(index: Int) = Box(pad + (index % 2) * (column + 12), top + (index / 2) * high, column, high)
  for ((index, item) in look.rest.take(shown).withIndex()) {
    val box = cell(index)
    val middle = box.y + box.h / 2
    val itemInk = stateInk(item, isOld)
    // What is down has the sign of its state in place of its mark, and says the word.
    if (item.isDown) sign(box.x + 3, middle, 22f, stateSign(item.state), itemInk) else mark(box.x, middle, item.mark)
    val text = if (item.isDown) "${item.name} ${item.word}" else item.name
    words(box.x + 40, middle, text, Style.ROW, itemInk, column - 40)
    tap(box, item.link, listOf(item.name, item.word.ifEmpty { item.state }))
  }
  if (shown < look.rest.size) {
    val box = cell(shown)
    words(box.x + 40, box.y + box.h / 2, look.more(shown), Style.ROW, Ink.QUIET, column - 40)
  }
}

/** Only names: a tap opens the page Services. */
private fun Layout.smallServices(look: ServicesLook, ink: Ink, glyph: Glyph?) {
  val isOld = look.age.isOld
  val first = look.first
  // The first line names only the one that is down. What happened stands below the machine.
  val title = first?.name
    ?: if (widthOf(look.title, Style.SECTION) <= width - 43 - pad) look.title else look.short
  headAlone(title, ink, look.age, glyph = glyph)
  val isNever = look.age.time.isEmpty() && look.text.isNotEmpty()
  val below = secondLine(if (isNever) look.text else look.name, look.age)
  if (isNever) return

  val high = max(26f, lineOf(Style.ROW) + 4)
  var y = below + 6
  if (first != null) {
    val state = max(24f, lineOf(Style.LINE))
    if (below + 1 + state <= height) words(pad, below + 1 + state / 2, first.since, Style.LINE, ink, width - 2 * pad)
    // The others stand where they stand when all run, from the second place on.
    y = max(y + high, below + 1 + state + 6)
  } else if (look.text.isNotEmpty() && y + lineOf(Style.LINE) <= height) {
    words(pad, y + lineOf(Style.LINE) / 2, look.text, Style.LINE, Ink.QUIET, width - 2 * pad)
  }
  val count = max(0, ((height - y - 4) / high).toInt())
  // One place is for a name, and not for how many more there are.
  val names = if (look.rest.size <= count) look.rest.size else max(count - 1, min(count, 1))
  for (item in look.rest.take(names)) {
    val text = if (item.isDown) "${item.name} ${item.word}" else item.name
    words(pad, y + high / 2, text, Style.ROW, stateInk(item, isOld), width - 2 * pad)
    y += high
  }
  if (names < look.rest.size && count > names) {
    words(pad, y + high / 2, look.more(names), Style.ROW, Ink.QUIET, width - 2 * pad)
  }
}

/** The fullest disk as a large number, and on a wide widget the next two beside it. */
internal fun Layout.space(look: SpaceLook) {
  val isOld = look.age.isOld
  val ink = if (isOld) Ink.QUIET else Ink.TEXT
  if (isNarrow) return smallSpace(look, ink)
  head(look.title, ink, look.age, second = look.name)
  val fullest = look.disks.firstOrNull()
  val others = look.disks.drop(1).take(2)
  val severity = fullest?.severity?.takeUnless { isOld }
  val number = fullest?.used ?: "–"
  // The others begin as far right as in the design, and further where the number needs more.
  val split = if (others.isEmpty()) width else max(width * 184 / 380, pad + widthOf(number, Style.NUMBER) + 16)
  val end = if (others.isEmpty()) width - pad else split - 28

  val top = headEnds - 1
  var scale = min(type.scale(Style.NUMBER), (height - top - lineOf(Style.ROW) - 16) / Style.NUMBER.line).coerceAtLeast(0.45f)
  val x = pad - 2
  val wanted = widthOf(number, Style.NUMBER, scale)
  if (wanted > end - x) scale *= (end - x) / wanted
  val line = Style.NUMBER.line * scale
  words(x, top + line / 2, number, Style.NUMBER, if (severity != null) severityInk(severity) else ink, end - x + 4, scale)
  // Low and large text: the name of the disk shrinks rather than leave the widget.
  val large = min(type.scale(Style.ROW), (height - top - line - 4) / Style.ROW.line)
  val row = Style.ROW.line * large
  val middle = min(top + line + row / 2 + 4, height - row / 2)
  var from = pad
  severitySign(severity)?.let {
    sign(from, middle, 18f, it, severityInk(severity))
    from += 24
  }
  words(from, middle, fullest?.name ?: look.text, Style.ROW, if (fullest == null) Ink.QUIET else ink, end - from, large)

  if (fullest != null) {
    val ends = middle + row / 2
    var barTop = height - 28
    if (barTop < ends + 2) barTop = height - 10
    val hasBar = barTop >= ends
    val free = lineOf(Style.TEXT)
    if (ends - 1 + free <= if (hasBar) barTop - 2 else height - 4) {
      words(pad, ends - 1 + free / 2, fullest.free, Style.TEXT, Ink.QUIET, end - pad)
    }
    if (hasBar) gauge(Box(pad, barTop, end - pad, 6f), fullest.percent, severity, isOld)
    val wide = if (others.isEmpty()) width else split - 12
    tap(Box(0f, top, wide, height - top), fullest.link, listOf(fullest.name, fullest.used, fullest.free))
  }

  val figure = lineOf(Style.FIGURE)
  val whole = figure + 14 + lineOf(Style.TEXT)
  val short = figure + 10
  var y = headEnds + 1
  // What is free stands below each bar where all have room for it.
  val isWhole = y + others.size * whole <= height - 4
  val high = if (isWhole) whole else short
  val gap = if (others.size > 1) ((height - 4 - y - others.size * high) / (others.size - 1)).coerceIn(0f, 8f) else 0f
  val right = width - pad - split
  for (disk in others) {
    if (y + short > height) break
    val said = disk.severity?.takeUnless { isOld }
    val used = wordsEnding(width - pad, y + figure / 2, disk.used, Style.FIGURE, if (said != null) severityInk(said) else ink, right)
    words(split, y + figure / 2, disk.name, Style.HEADLINE, Ink.QUIET, used - split - 6)
    gauge(Box(split, y + figure + 4, right, 6f), disk.percent, said, isOld)
    if (isWhole) words(split, y + figure + 14 + lineOf(Style.TEXT) / 2, disk.free, Style.TEXT, Ink.QUIET, right)
    tap(Box(split, y, right, min(high, height - y)), disk.link, listOf(disk.name, disk.used, disk.free))
    y += high + gap
  }
}

/** Only the fullest disk, and a tap on the whole widget opens it. */
private fun Layout.smallSpace(look: SpaceLook, ink: Ink) {
  val isOld = look.age.isOld
  val disk = look.disks.firstOrNull()
  val severity = disk?.severity?.takeUnless { isOld }
  headAlone(look.name, ink, look.age, glyph = severitySign(severity), glyphInk = severityInk(severity))
  val line = largeNumber(disk?.used ?: "–", "", if (severity != null) severityInk(severity) else ink)
  belowNumber(line, disk?.name ?: look.text, look.age, least = LEAST_NAME)
  if (disk == null) return

  val barTop = height - 26
  val hasBar = barTop >= line.ends + 4
  if (hasBar) gauge(Box(pad, barTop, width - 2 * pad, 6f), disk.percent, severity, isOld)
  val free = lineOf(Style.LINE)
  val floor = if (hasBar) barTop - 2 else height - 2
  if (line.ends - 1 + free <= floor) {
    words(pad, min(line.ends + 21, floor - free / 2), disk.free, Style.LINE, ink, width - 2 * pad)
  }
  tap(Box(0f, 0f, width, height), disk.link, listOf(disk.name, disk.used, disk.free))
}

/** What it is, the number and the machine. From 160 wide the time stands beside the first. */
internal fun Layout.number(look: NumberLook) {
  val isOld = look.age.isOld
  val severity = look.severity?.takeUnless { isOld }
  val ink = if (isOld) Ink.QUIET else severityInk(severity)
  val wordsInk = if (isOld) Ink.QUIET else Ink.TEXT
  val glyph = severitySign(severity)
  if (width < NUMBER_WIDE) return tinyNumber(look, ink, wordsInk, glyph)

  val what = max(lineOf(Style.LINE), lineOf(Style.TEXT))
  val value = lineOf(Style.FIGURE) - 2
  val name = lineOf(Style.LINE)
  // All three shrink together where the widget is too low.
  val fit = min(1f, (height - 2) / (what + value + name))
  var y = (height - (what + value + name) * fit) / 2

  var end = width - pad
  if (look.age.time.isNotEmpty()) {
    // On another day only the day.
    end = corner(
      y + what * fit / 2, look.age, look.age.day, hasAway = false, hasSign = true,
      high = 52f, scale = type.scale(Style.TEXT) * fit,
    )
  }
  words(pad, y + what * fit / 2, look.title, Style.LINE, Ink.QUIET, end - pad, type.scale(Style.LINE) * fit)
  y += what * fit

  val after = glyph ?: Glyph.AWAY.takeIf { isOld }
  val size = 18 * fit
  val most = width - 2 * pad - if (after != null) size + 8 else 0f
  val taken = words(pad, y + value * fit / 2, look.value, Style.FIGURE, ink, most, type.scale(Style.FIGURE) * fit)
  if (after != null) sign(pad + taken + 8, y + value * fit / 2, size, after, ink)
  y += value * fit

  words(pad, y + name * fit / 2, look.name, Style.LINE, wordsInk, width - 2 * pad, type.scale(Style.LINE) * fit)
}

/** In the size of 1 by 1: the three words in the middle, without time and sign. */
private fun Layout.tinyNumber(look: NumberLook, ink: Ink, wordsInk: Ink, glyph: Glyph?) {
  val small = lineOf(Style.SMALL)
  val figure = lineOf(Style.FIGURE)
  val fit = min(1f, height / (small + figure + small)).coerceAtLeast(0.7f)
  // Too low for all three: first the name goes, then what it is.
  val hasWhat = (small + figure) * fit <= height
  val hasName = (small + figure + small) * fit <= height
  var y = (height - (figure + (if (hasWhat) small else 0f) + if (hasName) small else 0f) * fit) / 2
  val smallScale = type.scale(Style.SMALL) * fit
  if (hasWhat) {
    val signRoom = if (glyph != null) 14 * fit + 3 else 0f
    val taken = min(widthOf(look.title, Style.SMALL, smallScale), width - 8 - signRoom)
    val x = (width - taken - signRoom) / 2
    if (glyph != null) sign(x, y + small * fit / 2, 14 * fit, glyph, ink)
    words(x + signRoom, y + small * fit / 2, look.title, Style.SMALL, Ink.QUIET, taken, smallScale)
    y += small * fit
  }
  var scale = type.scale(Style.FIGURE) * fit
  val wanted = widthOf(look.value, Style.FIGURE, scale)
  if (wanted > width - 8) scale *= (width - 8) / wanted
  wordsAround(width / 2, y + figure * fit / 2, look.value, Style.FIGURE, ink, width - 8, scale)
  y += figure * fit
  if (hasName) wordsAround(width / 2, y + small * fit / 2, look.name, Style.SMALL, wordsInk, width - 8, smallScale)
}
