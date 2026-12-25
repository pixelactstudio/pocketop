package app.pocketop.phone.widgets

import java.util.TimeZone
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The file is the one that src/lib/widgets.test.ts writes: read on 23 December at 08:14 UTC. */
class LooksTest {
  private val zone = TimeZone.getDefault()
  private val text = javaClass.getResource("/widgets.json")!!.readText()
  private val data = WidgetData.parse(text)
  private val read = 1_766_477_640_000L
  private val minute = 60_000L

  @Before
  fun utc() = TimeZone.setDefault(TimeZone.getTimeZone("UTC"))

  @After
  fun back() = TimeZone.setDefault(zone)

  private fun look(kind: Kind, machine: String? = "id-atlas", shows: String = "cpu", at: Long = read + minute, from: WidgetData = data) =
    Looks(from, at).of(kind, 7, machine?.let { WidgetSettings.One(it, shows) })

  @Test
  fun `reads what the app has written`() {
    assertEquals(listOf("forge", "atlas", "new", "drift"), data.machines.map { it.name })
    val (forge, atlas, new) = data.machines
    assertEquals("39.0 GB of 64 GB", atlas.values["memory"]!!.run { "$number $unit $beside" })
    assertEquals(listOf(2, 2), atlas.values["network"]!!.curves.map { it.size })
    assertNull(atlas.values["network"]!!.top)
    assertEquals(listOf(listOf(30f, 36f), listOf(18f, 22f), listOf(12f, 14f), listOf(9f, 11f), listOf(8f, 9f)), atlas.values["memory"]!!.layers)
    assertFalse("battery" in forge.values)
    assertTrue(new.values.isEmpty() && new.time == null)
    assertEquals(listOf("warning", "critical"), data.spans.map { it.severity })
  }

  @Test
  fun `a file of another form counts as none`() {
    assertSame(WidgetData.NOTHING, WidgetData.parse("""{"theme":"dark"}"""))
    assertSame(WidgetData.NOTHING, WidgetData.parse("half a fi"))
    assertEquals("pocketop:///", (look(Kind.ALL, from = WidgetData.NOTHING) as Missing).link)
  }

  @Test
  fun `is drawn again only when it shows something else`() {
    fun sign(at: Long, from: WidgetData = data, phone: Phone = Phone()) = Kind.entries.map {
      Looks(from, at, phone, to = 0).of(it, 7, WidgetSettings.One("id-atlas", "memory")).hashCode()
    }
    val before = sign(read + minute)
    fun changed(now: List<Int>) = Kind.entries.filterIndexed { index, _ -> now[index] != before[index] }
    assertEquals(emptyList<Kind>(), changed(sign(read + 30 * minute, WidgetData.parse(text))))
    // One machine was never read, so the time of all is not old.
    assertEquals(Kind.entries - Kind.ALERTS, changed(sign(read + 60 * minute)))
    assertEquals(Kind.entries.toList(), changed(sign(read + minute, phone = Phone(touched = setOf(7)))))
    assertEquals(emptyList<Kind>(), changed(sign(read + minute, phone = Phone(touched = setOf(8)))))
    val memory = WidgetData.parse(text.replace("39.0", "39.1"))
    assertEquals(listOf(Kind.MACHINE, Kind.GRAPH), changed(sign(read + minute, memory)))
  }

  @Test
  fun `counts as old after two readings that did not come, and 15 minutes`() {
    assertEquals(listOf(45L, 75L, 135L, 375L), listOf(15L, 30L, 60L, 180L).map { Looks.oldAfter(it * minute) / minute })
    fun isOld(after: Long, every: Long) = one(read + after * minute, Phone(every * minute)).age.isOld
    assertFalse(isOld(45, every = 15))
    assertTrue(isOld(46, every = 15))
    assertFalse(isOld(46, every = 30))
    assertFalse("only the open app reads", isOld(30 * 24 * 60, every = 0))
  }

  private fun one(at: Long, phone: Phone) =
    Looks(data, at, phone).of(Kind.MACHINE, 7, WidgetSettings.One("id-atlas", "cpu")) as OneMachine

  @Test
  fun `the graphs end now, or with the reading when only the open app reads`() {
    val later = read + 600 * minute
    fun ends(phone: Phone) = Kind.entries.map {
      when (val look = Looks(data, later, phone).of(it, 7, WidgetSettings.One("id-atlas", "cpu"))) {
        is AllMachines -> look.to
        is OneMachine -> look.to
        is OneGraph -> look.to
        is BatteryLook -> look.to
        is AlertsLook -> look.to
        is Missing -> 0L
      }
    }
    assertEquals(List(5) { later }, ends(Phone()))
    val time = data.machines[1].time!!
    val last = data.machines.mapNotNull { it.time }.max()
    val told = maxOf(last, data.spans.flatMap { listOfNotNull(it.from, it.to) }.max())
    assertEquals(listOf(last, time, time, time, told), ends(Phone(every = 0)))
  }

  @Test
  fun `says that it reads only on the widget that was tapped`() {
    val age = one(read + minute, Phone(touched = setOf(7))).age
    assertEquals(listOf("Reading", "08:14", "Reading"), listOf(age.text, age.time, age.says))
    val other = one(read + minute, Phone(touched = setOf(8))).age
    assertEquals(listOf("08:14", "Read at 08:14. Read again"), listOf(other.text, other.says))
    val old = one(read + 60 * minute, Phone(touched = setOf(7))).age
    assertTrue("the values keep their colour, only the sign goes", old.isOld && !old.hasSign)
    assertEquals("nothing was ever read", "", Age("", isOld = false, isReading = true).text)
  }

  @Test
  fun `without a network everything is grey and keeps its time`() {
    val age = one(read + minute, Phone(isOffline = true)).age
    assertEquals("08:14" to true, age.text to age.hasSign)
    val all = Looks(data, read + minute, Phone(isOffline = true)).of(Kind.ALL, 7, null) as AllMachines
    assertTrue(all.age.isOld && all.rows.all { it.isOld })
  }

  @Test
  fun `all machines`() {
    val all = look(Kind.ALL) as AllMachines
    assertEquals("4 machines, 2 alerts", all.title)
    assertEquals("Service nginx: failed", all.headline)
    assertEquals("forge, and 1 more alert", all.second)
    assertTrue(all.headlineLink.startsWith("pocketop:///machine/id-forge/alert?"))
    assertEquals("08:14" to false, all.age.time to all.age.isOld)
    val drift = all.rows.last()
    assertEquals(listOf("drift", null, "seen 06:14", true), listOf(drift.name, drift.cpu, drift.note, drift.isOld))
    assertEquals("34", all.rows[1].cpu!!.number)
  }

  @Test
  fun `with more than five the last row says how many are left`() {
    fun with(count: Int) = WidgetData("dark", List(count) { data.machines[1] }, emptyList())
    assertEquals(5 to 0, (look(Kind.ALL, from = with(5)) as AllMachines).run { rows.size to more })
    assertEquals(4 to 3, (look(Kind.ALL, from = with(7)) as AllMachines).run { rows.size to more })
  }

  @Test
  fun `when nothing was read any more all have their last values in grey`() {
    val later = look(Kind.ALL, at = read + 46 * minute) as AllMachines
    assertEquals("4 machines, 2 alerts", later.title)
    val three = WidgetData(data.theme, data.machines.filter { it.time != null }, data.spans)
    val all = look(Kind.ALL, at = read + 46 * minute, from = three) as AllMachines
    assertEquals("Not reachable", all.title)
    assertEquals("08:14" to true, all.age.time to all.age.isOld)
    assertTrue(all.rows.all { it.cpu != null && it.note.isEmpty() && it.isOld })
  }

  @Test
  fun `one machine and one graph`() {
    val one = look(Kind.MACHINE) as OneMachine
    assertEquals(listOf("34", "39.0", "91", "warning"), listOf(one.cpu!!.number, one.memory!!.number, one.disk!!.number, one.diskSeverity))
    val network = look(Kind.GRAPH, shows = "network") as OneGraph
    assertEquals(listOf("Network", "atlas", "8.4"), listOf(network.title, network.name, network.value!!.number))
    assertTrue((look(Kind.GRAPH, "id-drift") as OneGraph).age.isOld)
  }

  @Test
  fun `a machine that was removed has to be chosen again`() {
    assertEquals("pocketop:///widget?id=7", (look(Kind.GRAPH, "gone") as Missing).link)
    assertEquals("pocketop:///widget?id=7", (look(Kind.BATTERY, null) as Missing).link)
  }

  @Test
  fun battery() {
    assertEquals("3 h 20 min left", (look(Kind.BATTERY) as BatteryLook).second)
    assertEquals("Not reachable", (look(Kind.BATTERY, "id-drift") as BatteryLook).second)
    assertEquals("No battery", (look(Kind.BATTERY, "id-forge") as BatteryLook).second)
    assertEquals("", (look(Kind.BATTERY, "id-new") as BatteryLook).second)
  }

  @Test
  fun `an ignored alert is gone at once`() {
    val firing = look(Kind.ALERTS) as AlertsLook
    assertEquals(listOf("2 alerts", "Service nginx: failed", "critical"), listOf(firing.title, firing.second, firing.severity))
    val ignored = data.without(data.machines.flatMap { it.alerts }.map { it.id }.toSet())
    val fine = look(Kind.ALERTS, from = ignored) as AlertsLook
    assertEquals(listOf("All fine", "4 machines", null, 0), listOf(fine.title, fine.second, fine.severity, fine.spans.size))
    assertNull((look(Kind.MACHINE, from = ignored) as OneMachine).diskSeverity)
  }

  @Test
  fun `writes a time like the app does`() {
    val day = 86_400_000L
    assertEquals("08:14", Looks.moment(read, read))
    assertEquals("Mon 08:14", Looks.moment(read - day, read))
    assertEquals("16 Dec", Looks.moment(read - 7 * day, read))
  }

  @Test
  fun `a curve ends where the machine was off`() {
    val points = listOf(0, 15, 30, 90, 105).map { WidgetData.Point(it * minute, 1f) }
    assertEquals(listOf(3, 2), Pictures.parts(points).map { it.size })
    assertTrue(Pictures.parts(emptyList()).isEmpty())
  }
}
