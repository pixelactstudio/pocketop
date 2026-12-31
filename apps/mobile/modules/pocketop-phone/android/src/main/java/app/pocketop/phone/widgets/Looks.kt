package app.pocketop.phone.widgets

import app.pocketop.phone.widgets.WidgetData.Alert
import app.pocketop.phone.widgets.WidgetData.Machine
import app.pocketop.phone.widgets.WidgetData.Mark
import app.pocketop.phone.widgets.WidgetData.Span
import app.pocketop.phone.widgets.WidgetData.Value
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale
import kotlin.math.roundToInt

// What each widget says, decided from the data, its settings and the time. Drawing.kt only draws it.
// Everything old is grey and has its time. No widget says "live" or "now".

/**
 * When the values were read. A tap on it reads again. `time` is such as `08:14`, and empty when they
 * never were: then nothing stands there, and nothing can be tapped.
 */
internal data class Age(
  val time: String,
  /** Everything is grey: a machine or the network was not reached, or nothing was read for too long. */
  val isOld: Boolean,
  /** Somebody has tapped the time of this widget, and new values are on their way. */
  val isReading: Boolean = false,
) {
  /** What stands there. */
  val text: String get() = if (isReading && time.isNotEmpty()) "Reading" else time

  /** Where there is no room, only the day of an older one: `Tue` for `Tue 17:40`. */
  val day: String get() = if (':' in time) time.substringBefore(' ') else time

  /** With the crossed sign beside it. "Reading" takes the place of both. */
  val hasSign: Boolean get() = isOld && !isReading

  /** What TalkBack says for it. */
  val says: String get() = if (isReading) "Reading" else "Read at $time. Read again"
}

/** What a widget has to know about the phone. */
internal class Phone(
  /** How often the values are read, in milliseconds. Zero for only when the app is opened. */
  val every: Long = 15 * 60_000L,
  /** The widgets that somebody has tapped, by their number, until their reading is over. */
  val touched: Set<Int> = emptySet(),
  /** Somebody has tapped, and there was no network. */
  val isOffline: Boolean = false,
)

internal sealed interface Look {
  /** What a tap opens, or [Looks.READ_AGAIN]. Rows and values have their own, which lie above it. */
  val link: String

  /** Null when there is nothing to read. */
  val age: Age?
}

internal data class AllMachines(
  override val link: String,
  /** `5 machines, 2 alerts`, or `Not reachable` when that is so for all. */
  val title: String,
  /** For the size of 4 by 2: the worst alert in full, or `All fine`. */
  val headline: String,
  val headlineLink: String,
  /** Below the headline: `forge, and 1 more alert`. */
  val second: String,
  /** `critical`, `warning`, or null when nothing fires. */
  val severity: String?,
  override val age: Age,
  /** At most five, or four when there are more machines than fit. */
  val rows: List<Row>,
  /** How many machines have no row: `3 more`. Zero when all have one. */
  val more: Int,
  val to: Long,
) : Look {
  data class Row(
    val name: String,
    val link: String,
    /** Null when it is not known, which is a dash. */
    val cpu: Value?,
    /** The worst one, which makes the row higher. */
    val alert: Alert?,
    /** `seen 06:10` in place of the curve, when only this machine is away. */
    val note: String,
    val isOld: Boolean,
  )
}

/**
 * CPU with its curve in the size of 2 by 2, CPU with memory and disk in that of 4 by 2, and CPU with
 * its curve and all [figures] in that of 4 by 4.
 */
internal data class OneMachine(
  override val link: String,
  val name: String,
  override val age: Age,
  val cpu: Value?,
  val memory: Value?,
  val disk: Value?,
  /** Of the alert about that disk. */
  val diskSeverity: String?,
  /** Memory, the fullest disk, the network and heat. Without a sensor the battery, or only three. */
  val figures: List<Figure>,
  val to: Long,
) : Look {
  /** A value with a page of its own. */
  data class Figure(
    /** `Memory`, or the name of the disk. */
    val title: String,
    /** `39.0`, `91%`, `61 °C`, or a dash. */
    val number: String,
    /** `of 64 GB`, `1.4 TB free`, `MB/s down`, `No disks`, or nothing. */
    val beside: String,
    val link: String,
    /** `critical` or `warning` while a rule about that disk fires. */
    val severity: String?,
  )

  companion object {
    /** From this height on, all four stand below the graph. Only then the heat is read for it. */
    const val LARGE = 384f
  }
}

internal data class OneGraph(
  override val link: String,
  /** `CPU`, `Memory`, `Network`, `Disks`, `Temperature` or `Power`. */
  val title: String,
  val name: String,
  override val age: Age,
  /** Network and disks have two curves. */
  val value: Value?,
  /** Why there is no value: `No temperature sensor`, `Needs a newer Pocketop`, `Not read yet`. Or empty. */
  val note: String,
  val to: Long,
) : Look

/** The programs that use the most CPU or memory. */
internal data class ProgramsLook(
  /** The page Processes, sorted alike. */
  override val link: String,
  /** `CPU by program`. */
  val title: String,
  /** `CPU` with `cores`, or `Memory` with `GB` or `MB`, for the small one, whose rows have no unit. */
  val short: String,
  val unit: String,
  val name: String,
  override val age: Age,
  /** The most first, at most six. */
  val rows: List<Row>,
  /** In place of the rows: `Not read yet`, or `Nothing is busy`. Otherwise empty. */
  val text: String,
) : Look {
  data class Row(
    val name: String,
    val link: String,
    /** `6.1 cores`. */
    val value: String,
    /** `6.1`. */
    val short: String,
    val mark: Mark?,
  )
}

/** Up to six services and containers. One that does not run takes the headline. */
internal data class ServicesLook(
  /** The page Services. */
  override val link: String,
  /** `All 6 running` or `nginx failed`. When some are not known, `4 of 6 running` or `Not known`. */
  val title: String,
  /** `All running`, for narrow ones. */
  val short: String,
  val name: String,
  override val age: Age,
  /** The one in the headline. Null when none is down. */
  val first: Item?,
  /** All others: first those that are down too, and then as they were picked. */
  val rest: List<Item>,
  /** In place of everything: `Not read yet`. Otherwise empty. */
  val text: String,
) : Look {
  data class Item(
    val name: String,
    val link: String,
    /** `running`, `failed`, `stopped`, `gone` or `unknown`. Only `failed` has a colour. */
    val state: String,
    /** `failed`, `stopped`, `gone`, `not known`, or empty for one that runs. */
    val word: String,
    /** With its time, for the small one: `failed at 06:52`, `failed on Tue`, `failed on 3 Dec`. */
    val since: String,
    val mark: Mark?,
  ) {
    val isDown: Boolean get() = state != "running" && state != "unknown"
  }

  /** Below the first `shown` of [rest]: `3 more`, or below one that is down `3 more running`. */
  fun more(shown: Int): String {
    val left = rest.drop(shown)
    if (left.isEmpty()) return ""
    return "${left.size} more${if (first != null && left.all { it.state == "running" }) " running" else ""}"
  }
}

/** How full the disks of one machine are. */
internal data class SpaceLook(
  /** The page Disks. The small one opens the disk that it shows. */
  override val link: String,
  /** `Disk space`. */
  val title: String,
  val name: String,
  override val age: Age,
  /** At most three, the fullest first. */
  val disks: List<Row>,
  /** In place of the disks: `No disks` or `Not read yet`. Otherwise empty. */
  val text: String,
) : Look {
  data class Row(
    val name: String,
    val link: String,
    /** `91%`. */
    val used: String,
    val percent: Float,
    /** `1.4 TB free`. */
    val free: String,
    /** `critical` or `warning` while a rule about it fires. */
    val severity: String?,
  )
}

/** One value. In the size of 1 by 1 without time and sign, so there only TalkBack says how old it is. */
internal data class NumberLook(
  /** The machine. When it was never read, a tap reads. */
  override val link: String,
  /** `CPU`, `Memory`, `Disk`, `Temperature` or `Battery`. */
  val title: String,
  /** `34%`, `61 °C`, or a dash. */
  val value: String,
  val name: String,
  override val age: Age,
  /** `critical` or `warning` while a rule about that disk fires. */
  val severity: String?,
) : Look

internal data class BatteryLook(
  override val link: String,
  val name: String,
  override val age: Age,
  val value: Value?,
  /** `3 h 20 min left`, `Full at 09:19`, `Not reachable` or `No battery`. */
  val second: String,
  val to: Long,
) : Look {
  /** For a narrow one: `3 h 20 min`, `Charging`. Nothing for `Not reachable`, which the crossed sign says. */
  val short: String
    get() = when {
      second == "Not reachable" -> ""
      second.startsWith("Full at ") -> "Charging"
      else -> second.removeSuffix(" left")
    }
}

internal data class AlertsLook(
  override val link: String,
  /** `2 alerts` or `All fine`. */
  val title: String,
  /** The worst one, or how many machines there are. */
  val second: String,
  val severity: String?,
  override val age: Age,
  /** For the strip of the last 24 hours, where the worst colour wins. */
  val spans: List<Span>,
  /** Where the strip and all graphs end. They begin 24 hours before. */
  val to: Long,
) : Look

/** In place of everything else: no machine yet, nothing chosen, or the chosen one was removed. */
internal data class Missing(
  override val link: String,
  val text: String,
  /** Where there is no room. */
  val short: String = "Choose",
) : Look {
  override val age: Age? get() = null
}

internal class Looks(
  data: WidgetData,
  private val now: Long,
  private val phone: Phone = Phone(),
  /** In place of the time where the graphs end. */
  private val to: Long? = null,
) {
  private val oldest: Long = oldAfter(phone.every)
  private val machines = data.machines
  private val spans = data.spans
  private val alerts = machines.flatMap { machine -> machine.alerts.map { machine to it } }
    .sortedBy { (_, alert) -> if (alert.severity == "critical") 0 else 1 }
  private val isNobodyThere = machines.isNotEmpty() && machines.all(::isOld)
  private val lastTime = machines.mapNotNull { it.time }.maxOrNull()

  fun of(kind: Kind, id: Int, settings: WidgetSettings.One?): Look {
    if (machines.isEmpty()) return Missing(LIST, "Add a machine in Pocketop first", short = "Add")
    val isReading = id in phone.touched
    if (kind == Kind.ALL) return all(isReading)
    if (kind == Kind.ALERTS) return alerts(isReading)
    val machine = machines.find { it.id == settings?.machine } ?: return Missing("$SETUP$id", "Choose a machine")
    return when (kind) {
      Kind.GRAPH -> graph(machine, settings!!.shows, isReading)
      Kind.BATTERY -> battery(machine, isReading)
      Kind.PROGRAMS -> programs(machine, settings!!.shows, isReading)
      Kind.SERVICES -> services(machine, settings!!.picked, isReading) ?: Missing("$SETUP$id&choose=services", "Choose services")
      Kind.SPACE -> space(machine, isReading)
      Kind.NUMBER -> number(machine, settings!!.shows, isReading)
      else -> one(machine, isReading)
    }
  }

  private fun all(isReading: Boolean): AllMachines {
    val worst = alerts.firstOrNull()
    val fits = if (machines.size > MOST_ROWS) MOST_ROWS - 1 else machines.size
    val others = alerts.size - 1
    return AllMachines(
      link = LIST,
      title = if (isNobodyThere) NOT_REACHABLE else listOfNotNull(count(machines.size, "machine"), alertCount()).joinToString(),
      headline = worst?.second?.message ?: if (isNobodyThere) NOT_REACHABLE else FINE,
      headlineLink = worst?.second?.link ?: LIST,
      second = when {
        worst == null -> count(machines.size, "machine")
        others == 0 -> worst.first.name
        else -> "${worst.first.name}, and ${count(others, "more alert")}"
      },
      severity = worst?.second?.severity,
      age = age(lastTime, isNobodyThere, isReading),
      rows = machines.take(fits).map(::row),
      more = machines.size - fits,
      to = end(lastTime),
    )
  }

  private fun row(machine: Machine): AllMachines.Row {
    // When nobody was reached, all have their last values, with one time for all.
    val isAlone = isOld(machine) && !isNobodyThere
    val seen = listOfNotNull(machine.seen, machine.time).maxOrNull()
    return AllMachines.Row(
      name = machine.name,
      link = machine.link,
      cpu = if (isAlone) null else machine.values["cpu"],
      alert = machine.alerts.firstOrNull(),
      note = if (isAlone && seen != null) "seen ${moment(seen, now)}" else "",
      isOld = isOld(machine),
    )
  }

  private fun one(machine: Machine, isReading: Boolean) = OneMachine(
    link = machine.link,
    name = machine.name,
    age = age(machine, isReading),
    cpu = machine.values["cpu"],
    memory = machine.values["memory"],
    disk = machine.values["disk"],
    diskSeverity = severity(machine, 0),
    figures = figures(machine),
    to = end(machine.time),
  )

  private fun figures(machine: Machine): List<OneMachine.Figure> {
    fun figure(title: String, number: String, beside: String, page: String) =
      OneMachine.Figure(title, number, beside, "${machine.link}/$page", null)
    fun of(shows: String) = machine.values[shows]
    val disk = disks(machine).firstOrNull()
    val battery = of("battery")
    return listOfNotNull(
      // The unit stands once, in `of 64 GB`.
      of("memory")?.let { figure("Memory", if (it.beside.endsWith(it.unit)) it.number else "${it.number} ${it.unit}", it.beside, "memory") }
        ?: figure("Memory", NOTHING, "", "memory"),
      disk?.let { OneMachine.Figure(it.name, it.used, it.free, it.link, it.severity) }
        ?: figure("Disk", NOTHING, machine.missing["disk"].orEmpty(), "disks"),
      figure("Network", of("network")?.number ?: NOTHING, of("network")?.unit.orEmpty(), "network"),
      when {
        "heat" !in machine.missing -> figure("Temperature", of("heat")?.let { "${it.number} ${it.unit}" } ?: NOTHING, "", "heat")
        battery != null -> figure("Battery", battery.number + battery.unit, battery.beside, "battery")
        else -> null
      },
    )
  }

  private fun graph(machine: Machine, shows: String, isReading: Boolean): OneGraph {
    val age = age(machine, isReading)
    val value = machine.values[if (shows in GRAPHS) shows else "cpu"]
    // These two are only read for such a widget, and not every machine has them.
    val isMore = shows == "heat" || shows == "power"
    return OneGraph(
      link = if (!isMore) machine.link else if (age.time.isEmpty()) READ_AGAIN else "${machine.link}/$shows",
      title = GRAPHS[shows] ?: "CPU",
      name = machine.name,
      age = age,
      value = value,
      note = if (!isMore || value != null) "" else machine.missing[shows] ?: notYet(age),
      to = end(machine.time),
    )
  }

  private fun programs(machine: Machine, shows: String, isReading: Boolean): ProgramsLook {
    val by = if (shows == "memory") shows else "cpu"
    val name = if (by == "memory") "Memory" else "CPU"
    val found = machine.programs[by]
    val age = age(machine, isReading)
    return ProgramsLook(
      link = if (found == null) READ_AGAIN else "${machine.link}/running?part=processes&sort=$by",
      title = "$name by program",
      short = name,
      unit = found?.unit ?: if (by == "memory") "GB" else "cores",
      name = machine.name,
      age = age,
      rows = found?.rows.orEmpty().map { ProgramsLook.Row(it.name, it.link, it.value, it.short, it.mark) },
      text = if (found == null) notYet(age) else if (found.rows.isEmpty()) "Nothing is busy" else "",
    )
  }

  /** Null when nothing is picked. */
  private fun services(machine: Machine, picked: List<String>, isReading: Boolean): ServicesLook? {
    if (picked.isEmpty()) return null
    val age = age(machine, isReading)
    // One that was picked just now comes with the next reading.
    val all = picked.mapNotNull { machine.services[it] }.map { one ->
      val word = when (one.state) {
        "running" -> ""
        "unknown" -> "not known"
        else -> one.state
      }
      ServicesLook.Item(one.name, one.link, one.state, word, if (one.since == null || word.isEmpty()) word else "$word ${at(one.since)}", one.mark)
    }
    val down = all.filter { it.state == "failed" } + all.filter { it.isDown && it.state != "failed" }
    val first = down.firstOrNull()
    val running = all.count { it.state == "running" }
    val title = when {
      first != null -> "${first.name} ${first.word}"
      running == 0 -> "Not known"
      running < all.size -> "$running of ${all.size} running"
      all.size == 1 -> "Running"
      else -> "All ${all.size} running"
    }
    return ServicesLook(
      link = if (all.isEmpty()) READ_AGAIN else "${machine.link}/running?part=services",
      title = if (all.isEmpty()) "Services" else title,
      short = if (first == null && running == all.size && all.size > 1) "All running" else title,
      name = machine.name,
      age = age,
      first = first,
      rest = down.drop(1) + all.filterNot { it.isDown },
      text = if (all.isEmpty()) notYet(age) else "",
    )
  }

  private fun space(machine: Machine, isReading: Boolean): SpaceLook {
    val age = age(machine, isReading)
    val disks = disks(machine)
    return SpaceLook(
      link = if (age.time.isEmpty()) READ_AGAIN else "${machine.link}/disks",
      title = "Disk space",
      name = machine.name,
      age = age,
      disks = disks,
      text = if (disks.isNotEmpty()) "" else machine.missing["disk"] ?: notYet(age),
    )
  }

  private fun disks(machine: Machine): List<SpaceLook.Row> {
    if (machine.disks.isNotEmpty()) return machine.disks.mapIndexed { index, disk ->
      SpaceLook.Row(disk.name, disk.link, disk.used, disk.percent, disk.free, severity(machine, index))
    }
    // From the version before, which kept only the fullest one.
    val disk = machine.values["disk"] ?: return emptyList()
    return listOf(SpaceLook.Row(disk.beside, "${machine.link}/disks", disk.number + disk.unit, disk.percent ?: 0f, "", severity(machine, 0)))
  }

  /** Of the worst rule that fires for this disk. */
  private fun severity(machine: Machine, disk: Int): String? = machine.alerts.find { it.disk == disk }?.severity

  private fun number(machine: Machine, shows: String, isReading: Boolean): NumberLook {
    val value = machine.values[if (shows in NUMBERS) shows else "cpu"]
    return NumberLook(
      link = if (machine.time == null) READ_AGAIN else machine.link,
      title = NUMBERS[shows] ?: "CPU",
      value = when {
        value == null -> NOTHING
        shows == "heat" -> "${value.number} ${value.unit}"
        // It is in GB everywhere else.
        shows == "memory" -> value.percent?.let { "${it.roundToInt()}%" } ?: NOTHING
        else -> value.number + value.unit
      },
      name = machine.name,
      age = age(machine, isReading),
      severity = if (shows == "disk") severity(machine, 0) else null,
    )
  }

  /** Where the time stands, "Reading" stands there already. */
  private fun notYet(age: Age) = if (age.isReading && age.time.isEmpty()) "Reading" else "Not read yet"

  private fun battery(machine: Machine, isReading: Boolean): BatteryLook {
    val value = machine.values["battery"]
    return BatteryLook(
      link = machine.link,
      name = machine.name,
      age = age(machine, isReading),
      value = value,
      second = when {
        isOld(machine) -> NOT_REACHABLE
        value == null -> if (machine.time == null) "" else "No battery"
        else -> value.beside
      },
      to = end(machine.time),
    )
  }

  private fun alerts(isReading: Boolean): AlertsLook {
    val worst = alerts.firstOrNull()?.second
    return AlertsLook(
      link = worst?.link ?: LIST,
      title = alertCount() ?: if (isNobodyThere) NOT_REACHABLE else FINE,
      second = worst?.message ?: count(machines.size, "machine"),
      severity = worst?.severity,
      age = age(lastTime, isNobodyThere, isReading),
      spans = spans,
      // The alerts can be newer than the values.
      to = end((spans.flatMap { listOfNotNull(it.from, it.to) } + listOfNotNull(lastTime)).maxOrNull()),
    )
  }

  private fun alertCount(): String? = if (alerts.isEmpty()) null else count(alerts.size, "alert")

  /** Also without an attempt, such as while the phone has no network or sleeps. */
  private fun isOld(machine: Machine) =
    phone.isOffline || machine.isAway || machine.time != null && now - machine.time > oldest

  private fun age(machine: Machine, isReading: Boolean) = age(machine.time, isOld(machine), isReading)

  private fun age(time: Long?, isOld: Boolean, isReading: Boolean) =
    Age(if (time == null) "" else moment(time, now), isOld, isReading)

  /** `at 06:52` today, `on Tue` in the last week, otherwise `on 3 Dec`. */
  private fun at(time: Long): String = moment(time, now).let { if (' ' !in it) "at $it" else "on ${if (':' in it) it.substringBefore(' ') else it}" }

  /** When only the open app reads, the graphs show the day before that, and not an empty one. */
  private fun end(time: Long?): Long = to ?: if (phone.every > 0) now else time ?: now

  companion object {
    const val LIST = "pocketop:///"
    const val SETUP = "pocketop:///widget?id="
    const val MOST_ROWS = 5

    /** What a tap on the time does, in place of a link. */
    const val READ_AGAIN = "read again"

    /** Two readings did not come, and 15 minutes to spare. Never when only the open app reads. */
    fun oldAfter(every: Long): Long = if (every > 0) 2 * every + 15 * 60_000L else Long.MAX_VALUE

    private const val NOTHING = "–"
    private const val FINE = "All fine"
    private const val NOT_REACHABLE = "Not reachable"
    private val GRAPHS = mapOf(
      "cpu" to "CPU", "memory" to "Memory", "network" to "Network", "disks" to "Disks", "heat" to "Temperature", "power" to "Power",
    )
    private val NUMBERS = mapOf("cpu" to "CPU", "memory" to "Memory", "disk" to "Disk", "heat" to "Temperature", "battery" to "Battery")

    private fun count(value: Int, one: String) = "$value $one${if (value == 1) "" else "s"}"

    /** `08:14` today, `Tue 17:40` in the last week, otherwise `21 Aug`. The app speaks English. */
    fun moment(time: Long, now: Long): String {
      val midnight = Calendar.getInstance().apply {
        timeInMillis = now
        listOf(Calendar.HOUR_OF_DAY, Calendar.MINUTE, Calendar.SECOND, Calendar.MILLISECOND).forEach { set(it, 0) }
      }
      val today = midnight.timeInMillis
      midnight.add(Calendar.DAY_OF_YEAR, -6)
      val form = if (time >= today) "HH:mm" else if (time >= midnight.timeInMillis) "EEE HH:mm" else "d MMM"
      return SimpleDateFormat(form, Locale.ENGLISH).format(Date(time))
    }
  }
}
