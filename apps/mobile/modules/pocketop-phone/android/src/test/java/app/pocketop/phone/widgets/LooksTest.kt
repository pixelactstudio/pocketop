package app.pocketop.phone.widgets

import java.util.TimeZone
import org.json.JSONObject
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
      Looks(from, at, phone, to = 0).of(it, 7, WidgetSettings.One("id-atlas", "memory", listOf("service backup.service"))).hashCode()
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
    fun ends(phone: Phone) = Kind.entries.mapNotNull {
      when (val look = Looks(data, later, phone).of(it, 7, WidgetSettings.One("id-atlas", "cpu"))) {
        is AllMachines -> look.to
        is OneMachine -> look.to
        is OneGraph -> look.to
        is BatteryLook -> look.to
        is AlertsLook -> look.to
        else -> null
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
    assertEquals("nginx failed", all.headline)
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

  /** What an app from before the new widgets has written. */
  private val before = WidgetData.parse(
    JSONObject(text).apply {
      val all = getJSONArray("machines")
      for (index in 0 until all.length()) {
        val one = all.getJSONObject(index)
        for (name in listOf("missing", "disks", "programs", "services")) one.remove(name)
        for (name in listOf("heat", "power")) one.getJSONObject("values").remove(name)
        val alerts = one.getJSONArray("alerts")
        for (place in 0 until alerts.length()) alerts.getJSONObject(place).run { put("isDisk", remove("disk") == 0) }
      }
    }.toString(),
  )

  @Test
  fun `after an update of the app the old file still shows all that it has`() {
    assertEquals(4, before.machines.size)
    val one = look(Kind.MACHINE, from = before) as OneMachine
    assertEquals(listOf("34", "91", "warning"), listOf(one.cpu!!.number, one.disk!!.number, one.diskSeverity))
    assertEquals(listOf("39.0", "91%", "8.4", "–"), one.figures.map { it.number })
    assertEquals(listOf("/srv/media" to "91%"), (look(Kind.SPACE, from = before) as SpaceLook).disks.map { it.name to it.used })
    assertEquals("Not read yet", (look(Kind.PROGRAMS, from = before) as ProgramsLook).text)
    assertEquals("Not read yet", (look(Kind.GRAPH, shows = "heat", from = before) as OneGraph).note)
  }

  @Test
  fun `programs, the most first`() {
    val cpu = look(Kind.PROGRAMS) as ProgramsLook
    assertEquals(listOf("CPU by program", "CPU", "cores", "atlas", ""), listOf(cpu.title, cpu.short, cpu.unit, cpu.name, cpu.text))
    assertEquals(listOf("ffmpeg 6.1 cores 6.1", "postgres 1.5 cores 1.5", "node 1.0 cores 1.0"), cpu.rows.map { "${it.name} ${it.value} ${it.short}" })
    assertEquals("pocketop:///machine/id-atlas/running?part=processes&sort=cpu", cpu.link)
    assertEquals("pocketop:///machine/id-atlas/app?name=ffmpeg", cpu.rows[0].link)
    assertTrue(cpu.rows.all { it.mark!!.path.isNotEmpty() })
    val memory = look(Kind.PROGRAMS, shows = "memory") as ProgramsLook
    assertEquals(listOf("Memory by program", "GB", "14.2 GB"), listOf(memory.title, memory.unit, memory.rows[0].value))
    val never = look(Kind.PROGRAMS, "id-new") as ProgramsLook
    assertEquals(listOf("Not read yet", Looks.READ_AGAIN), listOf(never.text, never.link))
  }

  private fun services(machine: String, vararg picked: String, at: Long = read + minute, from: WidgetData = data) =
    Looks(from, at).of(Kind.SERVICES, 7, WidgetSettings.One(machine, "cpu", picked.toList()))

  @Test
  fun `services that all run are only names`() {
    val all = services("id-atlas", "service postgresql.service", "container jellyfin") as ServicesLook
    assertEquals(listOf("All 2 running", "All running", null), listOf(all.title, all.short, all.first))
    assertEquals(listOf("postgresql", "jellyfin"), all.rest.map { it.name + it.word + it.since })
    assertEquals(listOf("1 more", ""), listOf(all.more(1), all.more(2)))
    assertEquals("Running", (services("id-atlas", "container jellyfin") as ServicesLook).title)
  }

  @Test
  fun `a service that is down takes the headline, the failed one first`() {
    val stopped = services("id-atlas", "container jellyfin", "service postgresql.service", "service backup.service") as ServicesLook
    assertEquals(listOf("backup stopped", "stopped", "stopped at 05:14"), stopped.first!!.run { listOf(stopped.title, state, since) })
    assertEquals(listOf("jellyfin", "postgresql"), stopped.rest.map { it.name })
    assertEquals("1 more running", stopped.more(1))

    val picked = arrayOf("container redis", "container shop", "service mariadb.service", "service nginx.service")
    val failed = services("id-forge", *picked) as ServicesLook
    assertEquals("nginx failed", failed.title)
    assertEquals(listOf("shop gone", "redis not known", "mariadb "), failed.rest.map { "${it.name} ${it.word}" })
    assertEquals(listOf("2 more", "1 more running"), listOf(failed.more(1), failed.more(2)))
    // 23 December was a Tuesday. A container does not say since when.
    val day = 24 * 60 * minute
    fun since(at: Long) = (services("id-forge", *picked, at = at) as ServicesLook).first!!.since
    assertEquals(listOf("failed at 07:14", "failed on Tue", "failed on 23 Dec"), listOf(since(read), since(read + day), since(read + 8 * day)))
    assertEquals("gone", failed.rest[0].since)
  }

  @Test
  fun `services without data`() {
    val nothing = services("id-atlas") as Missing
    assertEquals(listOf("Choose services", "Choose", "pocketop:///widget?id=7&choose=services"), listOf(nothing.text, nothing.short, nothing.link))
    assertEquals("Not read yet", (services("id-new", "service x") as ServicesLook).text)
    assertEquals("Not known", (services("id-forge", "container redis") as ServicesLook).title)
    assertEquals("1 of 2 running", (services("id-forge", "container redis", "service mariadb.service") as ServicesLook).title)
  }

  @Test
  fun `disk space, with the colour of its rule`() {
    val space = look(Kind.SPACE) as SpaceLook
    assertEquals(
      listOf("/srv/media 91% 1.4 TB free warning", "/ 72% 512 GB free null", "/backup 33% 5.4 TB free null"),
      space.disks.map { "${it.name} ${it.used} ${it.free} ${it.severity}" },
    )
    assertEquals("pocketop:///machine/id-atlas/disks", space.link)
    val never = look(Kind.SPACE, "id-new") as SpaceLook
    assertEquals(listOf("Not read yet", Looks.READ_AGAIN), listOf(never.text, never.link))
  }

  @Test
  fun `one number`() {
    fun of(shows: String, machine: String = "id-atlas") = look(Kind.NUMBER, machine, shows) as NumberLook
    assertEquals(
      listOf("CPU 34% null", "Memory 61% null", "Disk 91% warning", "Temperature 61 °C null", "Battery 64% null"),
      listOf("cpu", "memory", "disk", "heat", "battery").map { of(it).run { "$title $value $severity" } },
    )
    assertEquals("–", of("battery", "id-forge").value)
    assertEquals(listOf("–", Looks.READ_AGAIN), of("cpu", "id-new").run { listOf(value, link) })
    assertEquals("pocketop:///machine/id-atlas", of("cpu").link)
  }

  @Test
  fun `the largest widget of a machine, with the battery where no sensor is`() {
    val figures = (look(Kind.MACHINE) as OneMachine).figures
    assertEquals(
      listOf("Memory 39.0 of 64 GB", "/srv/media 91% 1.4 TB free", "Network 8.4 MB/s down", "Temperature 61 °C "),
      figures.map { "${it.title} ${it.number} ${it.beside}" },
    )
    assertEquals(listOf(null, "warning", null, null), figures.map { it.severity })
    assertEquals("pocketop:///machine/id-atlas/heat", figures[3].link)
    fun without(vararg names: String): List<String> {
      val machine = with(data.machines[1]) {
        WidgetData.Machine(id, name, link, isAway, time, seen, alerts, values - names.toSet(), names.associateWith { "No $it" })
      }
      return (look(Kind.MACHINE, from = WidgetData("dark", listOf(machine), emptyList())) as OneMachine).figures.map { it.title }
    }
    assertEquals(listOf("Memory", "/srv/media", "Network", "Battery"), without("heat"))
    assertEquals(listOf("Memory", "/srv/media", "Network"), without("heat", "battery"))
  }

  @Test
  fun `heat and power say why there is nothing`() {
    val heat = look(Kind.GRAPH, shows = "heat") as OneGraph
    assertEquals(listOf("Temperature", "61", "Peak 78 °C", ""), listOf(heat.title, heat.value!!.number, heat.value!!.beside, heat.note))
    assertEquals("pocketop:///machine/id-atlas/power", (look(Kind.GRAPH, shows = "power") as OneGraph).link)
    assertEquals("the others open the machine", "pocketop:///machine/id-atlas", (look(Kind.GRAPH, shows = "network") as OneGraph).link)
    val machine = with(data.machines[1]) {
      WidgetData.Machine(id, name, link, isAway, time, seen, alerts, values - "power", mapOf("power" to "Needs a newer Pocketop"))
    }
    val none = look(Kind.GRAPH, shows = "power", from = WidgetData("dark", listOf(machine), emptyList())) as OneGraph
    assertEquals(listOf(null, "Needs a newer Pocketop"), listOf(none.value, none.note))
    assertEquals(Looks.READ_AGAIN, (look(Kind.GRAPH, "id-new", "heat") as OneGraph).link)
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
    assertEquals(listOf("2 alerts", "nginx failed", "critical"), listOf(firing.title, firing.second, firing.severity))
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
