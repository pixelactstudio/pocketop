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
    fun sign(at: Long, from: WidgetData = data, isReading: Boolean = false) = Kind.entries.map {
      Looks(from, at, isReading = isReading, to = 0).of(it, 7, WidgetSettings.One("id-atlas", "memory")).hashCode()
    }
    val before = sign(read + minute)
    fun changed(now: List<Int>) = Kind.entries.filterIndexed { index, _ -> now[index] != before[index] }
    assertEquals(emptyList<Kind>(), changed(sign(read + 30 * minute, WidgetData.parse(text))))
    // One machine was never read, so the time of all is not old.
    assertEquals(Kind.entries - Kind.ALERTS, changed(sign(read + 60 * minute)))
    assertEquals(Kind.entries.toList(), changed(sign(read + minute, isReading = true)))
    val memory = WidgetData.parse(text.replace("39.0", "39.1"))
    assertEquals(listOf(Kind.MACHINE, Kind.GRAPH), changed(sign(read + minute, memory)))
  }

  @Test
  fun `counts as old after three turns that did not happen`() {
    assertEquals(45 * minute, Looks.oldAfter(15 * minute))
    assertEquals(9 * 60 * minute, Looks.oldAfter(180 * minute))
    assertEquals("only the open app reads", 24 * 60 * minute, Looks.oldAfter(0))
    val late = Looks(data, read + 60 * minute, Looks.oldAfter(60 * minute)).of(Kind.MACHINE, 7, WidgetSettings.One("id-atlas", "cpu"))
    assertFalse((late as OneMachine).age.isOld)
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
    val later = look(Kind.ALL, at = read + Looks.OLD_MS + minute) as AllMachines
    assertEquals("4 machines, 2 alerts", later.title)
    val three = WidgetData(data.theme, data.machines.filter { it.time != null }, data.spans)
    val all = look(Kind.ALL, at = read + Looks.OLD_MS + minute, from = three) as AllMachines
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
