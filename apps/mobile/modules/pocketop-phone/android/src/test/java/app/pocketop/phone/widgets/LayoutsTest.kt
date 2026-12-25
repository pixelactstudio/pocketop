package app.pocketop.phone.widgets

import app.pocketop.phone.widgets.WidgetData.Point
import app.pocketop.phone.widgets.WidgetData.Value
import java.util.TimeZone
import kotlin.math.min
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Walks through the sizes that a person can drag, with the sample of the file and long names. */
class LayoutsTest {
  private val zone = TimeZone.getDefault()
  private val data = WidgetData.parse(javaClass.getResource("/widgets.json")!!.readText())
  private val read = 1_766_477_640_000L
  private val minute = 60_000L

  @Before
  fun utc() = TimeZone.setDefault(TimeZone.getTimeZone("UTC"))

  @After
  fun back() = TimeZone.setDefault(zone)

  private class Fake(val large: Float) : Type {
    override fun scale(style: Style) = min(large, style.most)
    override fun width(text: String, style: Style, scale: Float) = text.length * style.size * scale * 0.56f
  }

  private val long = WidgetData(
    data.theme,
    List(7) { index ->
      val one = data.machines[index % data.machines.size]
      with(one) {
        WidgetData.Machine(
          "$id-$index", "a-very-long-name-of-a-machine-$index", link, isAway, time, seen, alerts, values, missing, disks, programs, services,
        )
      }
    },
    data.spans,
  )

  private fun looks(from: WidgetData, at: Long, phone: Phone = Phone()): Map<Kind, List<Look>> = Kind.entries.associateWith { kind ->
    val looks = Looks(from, at, phone)
    if (kind == Kind.ALL || kind == Kind.ALERTS) return@associateWith listOf(looks.of(kind, 7, null))
    from.machines.map { it.id to it.services.keys.toList() }.plus("gone" to emptyList()).flatMap { (id, picked) ->
      val shows = when (kind) {
        Kind.GRAPH -> listOf("cpu", "memory", "network", "disks", "heat", "power")
        Kind.PROGRAMS -> listOf("cpu", "memory")
        Kind.NUMBER -> listOf("cpu", "heat")
        else -> listOf("cpu")
      }
      shows.map { looks.of(kind, 7, WidgetSettings.One(id, it, picked)) }
    }
  }

  /** Every widget of the tests has the number 7, and somebody has tapped its time. */
  private val tapped = Phone(touched = setOf(7))

  /** The smallest size of each, from res/xml. */
  private val smallest = mapOf(
    Kind.ALL to (250 to 110), Kind.MACHINE to (110 to 110), Kind.GRAPH to (180 to 110),
    Kind.BATTERY to (110 to 110), Kind.ALERTS to (110 to 40), Kind.PROGRAMS to (110 to 110),
    Kind.SERVICES to (110 to 110), Kind.SPACE to (110 to 110), Kind.NUMBER to (40 to 40),
  )

  @Test
  fun `nothing reaches outside, and no words lie on others, in any size`() {
    val wrong = mutableSetOf<String>()
    for (from in listOf(data, long, WidgetData.NOTHING)) for (at in listOf(read + minute, read + 24 * 60 * minute)) {
      val all = listOf(looks(from, at), looks(from, at, tapped)).flatMap { it.entries }
      for ((kind, looks) in all) for (look in looks) for (large in listOf(1f, 1.3f, 2f)) {
        val (least, lowest) = smallest.getValue(kind)
        for (width in least..640 step 7) for (height in lowest..620 step 7) {
          val where = "$kind ${look::class.simpleName} ${width}x$height at $large"
          val pieces = pieces(look, width.toFloat(), height.toFloat(), Fake(large))
          if (pieces.isEmpty()) wrong += "$where is empty"
          for ((box) in pieces) {
            if (box.x < -0.5f || box.y < -0.5f || box.right > width + 0.5f || box.bottom > height + 0.5f) wrong += "$where has $box outside"
          }
          // The values in the rings are fitted to their ring, and lie in its middle.
          val words = pieces.filter { (it.draws as? Draws.Words)?.style.let { style -> style != null && style != Style.CIRCLE } }
          for ((index, one) in words.withIndex()) for (other in words.drop(index + 1)) {
            if (overlap(one.box, other.box)) wrong += "$where has ${one.draws} on ${other.draws}"
          }
        }
      }
    }
    assertTrue(wrong.take(20).joinToString("\n"), wrong.isEmpty())
  }

  private fun overlap(a: Box, b: Box) =
    min(a.right, b.right) - maxOf(a.x, b.x) > 1 && min(a.bottom, b.bottom) - maxOf(a.y, b.y) > 3

  private fun words(pieces: List<Piece>) = pieces.mapNotNull { piece -> (piece.draws as? Draws.Words)?.let { it.text to piece.box } }.toMap()

  private fun of(kind: Kind, machine: String = "id-atlas", from: WidgetData = data) =
    Looks(from, read + minute).of(kind, 7, WidgetSettings.One(machine, "cpu"))

  @Test
  fun `stands where the design has it`() {
    val wide = words(pieces(of(Kind.MACHINE), 380f, 192f, Fake(1f)))
    assertEquals(184f, wide.getValue("atlas").x, 0.5f)
    assertEquals(62f + 4, wide.getValue("Memory").y, 1f)
    val alerts = pieces(of(Kind.ALERTS), 186f, 92f, Fake(1f))
    assertEquals(46f, words(alerts).getValue("Service nginx: failed").y, 0.5f)
    assertEquals(Box(20f, 77f, 146f, 6f), alerts.last { it.draws is Draws.Shapes }.box)
  }

  @Test
  fun `the memory has a layer for each program, and one curve in grey when it is old`() {
    fun graph(at: Long) = pieces(Looks(data, at).of(Kind.GRAPH, 7, WidgetSettings.One("id-atlas", "memory")), 380f, 192f, Fake(1f))
    val pieces = graph(read + minute)
    val layers = pieces.filter { it.draws is Draws.Area }
    assertEquals(listOf(Ink.LAYER1, Ink.LAYER2, Ink.LAYER3, Ink.LAYER4, Ink.LAYER5, Ink.LAYER_REST), layers.map { it.ink })
    assertTrue(layers.all { it.box.bottom == 192f } && layers.zipWithNext().all { (above, below) -> above.box.y < below.box.y })
    // As high as its part of all memory: 9 of 100 percent for the rest, with 8 left free above.
    val graph = pieces.single { it.draws is Draws.Curve }
    assertEquals((graph.box.h - 8) * 0.09f, layers.last().box.h, 0.1f)
    assertEquals(Ink.SHEET, graph.ink)
    assertEquals(5, (graph.draws as Draws.Curve).parts.size)

    val old = graph(read + 24 * 60 * minute - 40 * minute)
    assertTrue(old.none { it.draws is Draws.Area })
    assertEquals(listOf(Ink.OLD), old.filter { it.draws is Draws.Curve }.map { it.ink })
  }

  @Test
  fun `seven machines in the size of 4 by 3 are four and a line that says so`() {
    val rows = pieces(of(Kind.ALL, from = long), 380f, 292f, Fake(1f))
    val shown = rows.count { (it.draws as? Draws.Tap)?.link?.startsWith("pocketop:") == true }
    assertTrue("${7 - shown} more" in words(rows))
  }

  @Test
  fun `a tap on the time of every widget reads again, and lies on no row`() {
    for ((kind, looks) in looks(data, read + minute)) for (look in looks.filter { it !is Missing }) for (large in listOf(1f, 2f)) {
      val (width, height) = smallest.getValue(kind)
      val pieces = pieces(look, width.toFloat(), height.toFloat(), Fake(large))
      val age = look.age ?: continue
      val time = words(pieces)[age.text] ?: continue
      val tap = pieces.last { (it.draws as? Draws.Tap)?.link == Looks.READ_AGAIN }
      // Below 250 wide the time can stand below the corner, which then has the sign alone.
      val shown = pieces.firstOrNull { (it.draws as? Draws.Sign)?.glyph == Glyph.AGAIN }?.box ?: time
      assertTrue("$kind at $large", tap.box.x <= shown.x && tap.box.right >= shown.right && tap.box.bottom >= shown.bottom - 1)
      assertTrue("$kind at $large", tap.box.w >= 48 && tap.box.h >= min(48f, height.toFloat()))
      val above = pieces.drop(pieces.indexOf(tap) + 1).filter { it.draws is Draws.Tap }
      assertTrue("$kind at $large", above.none { overlap(it.box, time) })
    }
  }

  private fun signs(pieces: List<Piece>) = pieces.mapNotNull { (it.draws as? Draws.Sign)?.glyph }

  @Test
  fun `the sign ends 19 before the edge, and a tap reaches from 12 left of the time to the edge`() {
    val graph = pieces(of(Kind.GRAPH), 380f, 192f, Fake(1f))
    val sign = graph.single { (it.draws as? Draws.Sign)?.glyph == Glyph.AGAIN }.box
    val time = words(graph).getValue("08:14")
    assertEquals(361f, sign.right, 0.5f)
    assertEquals(sign.x - 4, time.right, 0.5f)
    val tap = graph.last()
    assertEquals(Looks.READ_AGAIN, (tap.draws as Draws.Tap).link)
    assertEquals(time.x - 12, tap.box.x, 0.5f)
    assertEquals(380f, tap.box.right, 0.5f)
    assertEquals(52f, tap.box.h, 0.5f)
  }

  @Test
  fun `narrow alerts have the sign alone in the corner and the time at the end of the second line`() {
    val alerts = pieces(of(Kind.ALERTS), 186f, 92f, Fake(1f))
    assertEquals(Box(153f, 24f, 14f, 14f), alerts.single { (it.draws as? Draws.Sign)?.glyph == Glyph.AGAIN }.box)
    val time = words(alerts).getValue("08:14")
    assertEquals(47f, time.y, 0.5f)
    assertEquals(167f, time.right, 0.5f)
    assertEquals(72f, alerts.last().box.h, 0.5f)

    val wide = pieces(of(Kind.ALERTS), 380f, 92f, Fake(1f))
    assertEquals(21f, words(wide).getValue("08:14").y, 0.5f)
    assertTrue(Glyph.AGAIN in signs(wide))

    val low = pieces(of(Kind.ALERTS), 186f, 40f, Fake(1f))
    assertTrue("08:14" in words(low))
    assertTrue(Glyph.AGAIN !in signs(low))
  }

  @Test
  fun `below 250 wide the crossed sign gives way to the name, and then the clock of an older day`() {
    val programs = ProgramsLook("", "CPU by program", "CPU", "cores", "homeserver", Age("Tue 17:40", true), emptyList(), "")
    fun shown(width: Float): List<String> {
      val pieces = pieces(programs, width, 192f, Fake(1f))
      return listOfNotNull(
        "crossed".takeIf { Glyph.AWAY in signs(pieces) },
        words(pieces).keys.single { it.startsWith("Tue") },
        "again".takeIf { Glyph.AGAIN in signs(pieces) },
      )
    }
    assertEquals(listOf("crossed", "Tue 17:40", "again"), shown(230f))
    assertEquals(listOf("Tue 17:40", "again"), shown(186f))
    assertEquals(listOf("Tue", "again"), shown(164f))
  }

  @Test
  fun `below 250 wide the name and the sign stand first, and what it is beside the time below the number`() {
    val small = pieces(of(Kind.MACHINE), 186f, 192f, Fake(1f))
    assertEquals(Box(153f, 24f, 14f, 14f), small.single { (it.draws as? Draws.Sign)?.glyph == Glyph.AGAIN }.box)
    val cpu = words(small).getValue("CPU")
    val time = words(small).getValue("08:14")
    assertEquals(cpu.y, time.y, 0.5f)
    assertEquals(104f, time.y, 0.5f)
    assertEquals(167f, time.right, 0.5f)
    // The tap stays in the corner.
    assertEquals(Box(138f, 0f, 48f, 52f), small.last().box)
  }

  @Test
  fun `a narrow battery says less, and the crossed sign takes the place of Not reachable`() {
    fun shown(second: String, width: Float, isOld: Boolean = false): Set<String> {
      val look = BatteryLook("", "drift", Age("08:14", isOld), null, second, read)
      val pieces = pieces(look, width, 192f, Fake(1f))
      return words(pieces).keys - setOf("drift", "–", "08:14") + if (Glyph.AWAY in signs(pieces)) setOf("crossed") else emptySet()
    }
    assertEquals(setOf("3 h 20 min left"), shown("3 h 20 min left", 230f))
    assertEquals(setOf("3 h 20 min"), shown("3 h 20 min left", 186f))
    assertEquals(setOf("Charging"), shown("Full at 09:19", 186f))
    assertEquals(setOf("Not reachable"), shown("Not reachable", 230f, isOld = true))
    assertEquals(setOf("crossed"), shown("Not reachable", 186f, isOld = true))
  }

  @Test
  fun `while it reads, nothing but the corner changes`() {
    val corner = setOf("08:14", "06:14", "Reading", "Not read yet")
    fun rest(look: Look, height: Float) = pieces(look, 380f, height, Fake(1f))
      .mapNotNull { piece -> (piece.draws as? Draws.Words)?.takeIf { it.text !in corner }?.let { it.text to piece.box } }
    val reading = looks(data, read + minute, tapped)
    for ((kind, looks) in looks(data, read + minute)) {
      for ((look, other) in looks.zip(reading.getValue(kind))) {
        val height = if (kind == Kind.ALERTS) 92f else 192f
        assertEquals("$kind", rest(look, height), rest(other, height))
      }
    }
  }

  @Test
  fun `while it reads, that takes the place of the time and the crossed sign`() {
    val look = of(Kind.GRAPH, "id-drift") as OneGraph
    fun crossed(age: Age) = signs(pieces(look.copy(age = age), 380f, 192f, Fake(1f))).count { it == Glyph.AWAY }
    assertEquals(1, crossed(look.age))
    assertEquals(0, crossed(look.age.copy(isReading = true)))
    val reading = pieces(look.copy(age = look.age.copy(isReading = true)), 380f, 192f, Fake(1f))
    assertTrue("Reading" in words(reading))
    assertTrue(Glyph.AGAIN !in signs(reading))
  }

  @Test
  fun `a battery is green where it charged, with a moon where it slept`() {
    val curve = listOf(0, 15, 30, 45, 300, 315).zip(listOf(60f, 50f, 70f, 80f, 75f, 70f))
      .map { (minutes, value) -> Point(read - 6 * 60 * minute + minutes * minute, value) }
    val battery = Value("70", "%", "", 70f, listOf(curve), 100f, false)
    val pieces = pieces(BatteryLook("", "drift", Age("08:14", false), battery, "On battery", read), 186f, 192f, Fake(1f))
    assertTrue(pieces.any { it.draws is Draws.Curve && it.ink == Ink.CHARGING })
    assertEquals(1, pieces.count { (it.draws as? Draws.Sign)?.glyph == Glyph.ASLEEP })
  }

  private fun ofNew(kind: Kind, shows: String = "cpu", machine: String = "id-atlas"): Look {
    val picked = data.machines.first { it.id == machine }.services.keys.toList()
    return Looks(data, read + minute).of(kind, 7, WidgetSettings.One(machine, shows, picked))
  }

  private fun links(pieces: List<Piece>) = pieces.mapNotNull { (it.draws as? Draws.Tap)?.link }.filter { it != Looks.READ_AGAIN }

  @Test
  fun `programs are three rows of 48 in the size of 4 by 2 and more in a higher one`() {
    val look = ofNew(Kind.PROGRAMS) as ProgramsLook
    val many = look.copy(rows = List(6) { look.rows[0].copy(name = "program $it", link = "row $it") })
    fun rows(height: Float) = pieces(many, 380f, height, Fake(1f)).filter { (it.draws as? Draws.Tap)?.link?.startsWith("row") == true }
    assertEquals(listOf(48f, 96f, 144f), rows(192f).map { it.box.y })
    assertEquals(5, rows(292f).size)
    assertTrue((rows(192f) + rows(292f)).all { it.box.h == 48f })
    val plate = pieces(many, 380f, 192f, Fake(1f)).first { it.ink == Ink.RAISED }
    assertEquals(Box(20f, 58f, 28f, 28f), plate.box)
    assertEquals(60f, words(pieces(many, 380f, 192f, Fake(1f))).getValue("program 0").x, 0.5f)
  }

  @Test
  fun `small programs have the short values, and no rows to tap`() {
    val pieces = pieces(ofNew(Kind.PROGRAMS), 186f, 192f, Fake(1f))
    val rows = (ofNew(Kind.PROGRAMS) as ProgramsLook).rows
    assertTrue(rows.take(3).all { it.name in words(pieces) && it.short in words(pieces) })
    assertTrue(links(pieces).isEmpty())
  }

  @Test
  fun `one service that failed is named first, and the others stand where they stand when all run`() {
    val look = ofNew(Kind.SERVICES, machine = "id-forge") as ServicesLook
    val running = ServicesLook.Item("one", "", "running", "", "", null)
    val failed = look.copy(rest = List(5) { running.copy(name = "service $it") })
    val small = words(pieces(failed, 186f, 192f, Fake(1f)))
    assertEquals(look.first!!.since, small.keys.single { it.startsWith("failed") })
    assertEquals(100f + 2, small.getValue("service 0").y, 0.5f)
    assertTrue("service 1" in small && "service 2" !in small && "3 more running" in small)

    val all = failed.copy(first = null, rest = List(6) { running.copy(name = "service $it") }, title = "All 6 running", short = "All running")
    val fine = words(pieces(all, 186f, 192f, Fake(1f)))
    assertEquals(74f + 2, fine.getValue("service 0").y, 0.5f)
    assertEquals(100f + 2, fine.getValue("service 1").y, 0.5f)
    assertTrue("service 2" in fine && "3 more" in fine)
    assertTrue("All running" in words(pieces(all, 164f, 192f, Fake(1f))))
  }

  @Test
  fun `wide services have the sign of the state in place of the mark of one that is down`() {
    val look = ofNew(Kind.SERVICES, machine = "id-forge")
    val pieces = pieces(look, 380f, 192f, Fake(1f))
    // nginx failed is the headline, shop is gone and stands first of the rest.
    assertEquals(listOf(Glyph.CRITICAL, Glyph.STOPPED), signs(pieces).filter { it == Glyph.CRITICAL || it == Glyph.STOPPED })
    assertEquals(2, pieces.count { it.ink == Ink.RAISED })
    assertTrue("shop gone" in words(pieces))
  }

  @Test
  fun `a small disk space opens its disk, and a wide one has the next two beside it`() {
    val look = ofNew(Kind.SPACE) as SpaceLook
    val small = pieces(look, 186f, 192f, Fake(1f))
    val whole = small.single { (it.draws as? Draws.Tap)?.link == look.disks[0].link }
    assertEquals(Box(0f, 0f, 186f, 192f), whole.box)

    val wide = pieces(look, 380f, 192f, Fake(1f))
    assertEquals(look.disks.map { it.link }, links(wide))
    assertEquals(184f, words(wide).getValue("/").x, 0.5f)
    assertTrue(look.disks.all { it.free in words(wide) })
  }

  @Test
  fun `one number has no time in the size of 1 by 1, and only the day of an older one beside it`() {
    val look = ofNew(Kind.NUMBER) as NumberLook
    val tiny = pieces(look, 90f, 90f, Fake(1f))
    assertEquals(setOf("CPU", look.value, "atlas"), words(tiny).keys)
    assertTrue(signs(tiny).isEmpty())
    val wide = pieces(look.copy(age = Age("Tue 17:40", false)), 186f, 92f, Fake(1f))
    assertEquals(setOf("CPU", "Tue", look.value, "atlas"), words(wide).keys)
    assertEquals(12f, words(wide).getValue("CPU").y, 0.5f)
  }

  @Test
  fun `one machine has four values from 384 high, two from 290, and the ring below that`() {
    val look = ofNew(Kind.MACHINE) as OneMachine
    fun figures(height: Float) = links(pieces(look, 380f, height, Fake(1f))).size
    assertEquals(4, figures(392f))
    assertEquals(2, figures(300f))
    assertTrue(pieces(look, 380f, 289f, Fake(1f)).any { it.draws is Draws.Arc })
    val large = words(pieces(look, 380f, 392f, Fake(1f)))
    assertEquals(204f + 14, large.getValue("Memory").y, 0.5f)
  }

  @Test
  fun `what is missing is said in short where the long words have no room`() {
    val missing = Missing("", "Choose a machine")
    assertEquals(setOf("Choose"), words(pieces(missing, 90f, 92f, Fake(1f))).keys)
    assertEquals(setOf("Choose a machine"), words(pieces(missing, 186f, 92f, Fake(1f))).keys)
  }
}
