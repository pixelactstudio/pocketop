package app.pocketop.phone.widgets

import app.pocketop.phone.widgets.WidgetData.Alert
import app.pocketop.phone.widgets.WidgetData.Machine
import app.pocketop.phone.widgets.WidgetData.Span
import app.pocketop.phone.widgets.WidgetData.Value
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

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
  /** What a tap opens. The rows of [AllMachines] have their own. */
  val link: String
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
  val age: Age,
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

/** CPU with its curve in the size of 2 by 2, CPU with memory and disk in that of 4 by 2. */
internal data class OneMachine(
  override val link: String,
  val name: String,
  val age: Age,
  val cpu: Value?,
  val memory: Value?,
  val disk: Value?,
  /** Of the alert about that disk. */
  val diskSeverity: String?,
  val to: Long,
) : Look

internal data class OneGraph(
  override val link: String,
  /** `CPU`, `Memory`, `Network` or `Disks`. */
  val title: String,
  val name: String,
  val age: Age,
  /** Network and disks have two curves. */
  val value: Value?,
  val to: Long,
) : Look

internal data class BatteryLook(
  override val link: String,
  val name: String,
  val age: Age,
  val value: Value?,
  /** `3 h 20 min left`, `Full at 09:19`, `Not reachable` or `No battery`. */
  val second: String,
  val to: Long,
) : Look

internal data class AlertsLook(
  override val link: String,
  /** `2 alerts` or `All fine`. */
  val title: String,
  /** The worst one, or how many machines there are. */
  val second: String,
  val severity: String?,
  val age: Age,
  /** For the strip of the last 24 hours, where the worst colour wins. */
  val spans: List<Span>,
  /** Where the strip and all graphs end. They begin 24 hours before. */
  val to: Long,
) : Look

/** In place of everything else: no machine yet, none chosen, or the chosen one was removed. */
internal data class Missing(override val link: String, val text: String) : Look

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
    if (machines.isEmpty()) return Missing(LIST, "Add a machine in Pocketop first")
    val isReading = id in phone.touched
    if (kind == Kind.ALL) return all(isReading)
    if (kind == Kind.ALERTS) return alerts(isReading)
    val machine = machines.find { it.id == settings?.machine } ?: return Missing("$SETUP$id", "Choose a machine")
    return when (kind) {
      Kind.GRAPH -> graph(machine, settings!!.shows, isReading)
      Kind.BATTERY -> battery(machine, isReading)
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
    age = age(machine.time, isOld(machine), isReading),
    cpu = machine.values["cpu"],
    memory = machine.values["memory"],
    disk = machine.values["disk"],
    diskSeverity = machine.alerts.find { it.isDisk }?.severity,
    to = end(machine.time),
  )

  private fun graph(machine: Machine, shows: String, isReading: Boolean) = OneGraph(
    link = machine.link,
    title = TITLES[shows] ?: "CPU",
    name = machine.name,
    age = age(machine.time, isOld(machine), isReading),
    value = machine.values[if (shows in TITLES) shows else "cpu"],
    to = end(machine.time),
  )

  private fun battery(machine: Machine, isReading: Boolean): BatteryLook {
    val value = machine.values["battery"]
    return BatteryLook(
      link = machine.link,
      name = machine.name,
      age = age(machine.time, isOld(machine), isReading),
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

  private fun age(time: Long?, isOld: Boolean, isReading: Boolean) =
    Age(if (time == null) "" else moment(time, now), isOld, isReading)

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

    private const val FINE = "All fine"
    private const val NOT_REACHABLE = "Not reachable"
    private val TITLES = mapOf("cpu" to "CPU", "memory" to "Memory", "network" to "Network", "disks" to "Disks")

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
