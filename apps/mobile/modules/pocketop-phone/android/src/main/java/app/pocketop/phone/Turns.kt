package app.pocketop.phone

import java.util.Calendar

/**
 * What the phone does in the background, and when. Without Android, so that the tests can ask it.
 *
 * The question for alerts and the whole reading for the widgets each have their own time. The work
 * comes as often as the more frequent one, and does in one turn whatever is due then.
 */
internal data class Plan(
  /** Messages are wanted, and Android allows them. */
  val alerts: Boolean,
  /** How often the widgets get new values. Zero without a widget, and for "only when I open the app". */
  val every: Long,
) {
  /** Zero when there is nothing to do. */
  val period: Long get() = if (alerts) Turns.ALERTS_MS else every

  fun readsValues(read: Long, now: Long): Boolean = every > 0 && Turns.isDue(read, every, now)

  fun asksForAlerts(heard: Long, now: Long): Boolean = alerts && Turns.isDue(heard, Turns.ALERTS_MS, now)

  /** `read` was the last whole reading, `heard` the last time the alerts were asked for. */
  fun next(read: Long, heard: Long, now: Long): Long = listOfNotNull(
    Turns.next(heard, Turns.ALERTS_MS, now).takeIf { alerts },
    Turns.next(read, every, now).takeIf { every > 0 },
  ).minOrNull() ?: now
}

internal object Turns {
  /** The shortest time that Android allows. Only the alerts, so it stays, whatever the widgets do. */
  const val ALERTS_MS = 15 * 60_000L

  /** So many late readings in a row are more than chance. */
  const val LATE = 3

  /** A little early is fine. Also when the last one lies ahead: then the clock was set back. */
  fun isDue(last: Long, every: Long, now: Long): Boolean = last > now || now - last >= every * 9 / 10

  /** One whole time after the last one, so that what the open app has shown is not read again. */
  fun next(last: Long, every: Long, now: Long): Long = if (last > now) now else maxOf(now, last + every)

  /**
   * How many readings in a row came more than twice as late as chosen. That is the only proof there is
   * of lists such as "Sleeping apps". `awaited` is when the reading could be expected, `hasCome` is
   * false when the app was opened before it came.
   *
   * Only by day: Android lets a phone that lies still at night read rarely, and that is as it should
   * be. A battery saver explains it as well.
   */
  fun late(count: Int, awaited: Long, every: Long, now: Long, wasSaving: Boolean, hasCome: Boolean): Int = when {
    now - awaited <= every -> if (hasCome) 0 else count
    wasSaving || !isOneDay(awaited, now) -> count
    else -> count + 1
  }

  /** How long nothing had come at a late reading. Only by day: a night counts from 8 o'clock on. */
  fun gap(read: Long, now: Long): Long {
    val morning = Calendar.getInstance().apply {
      timeInMillis = now
      set(Calendar.HOUR_OF_DAY, 8)
      listOf(Calendar.MINUTE, Calendar.SECOND, Calendar.MILLISECOND).forEach { set(it, 0) }
    }
    return now - maxOf(read, morning.timeInMillis)
  }

  /** Both between 8 and 22 o'clock of the same day. */
  private fun isOneDay(from: Long, to: Long): Boolean {
    val (one, other) = listOf(from, to).map { Calendar.getInstance().apply { timeInMillis = it } }
    val isSame = listOf(Calendar.YEAR, Calendar.DAY_OF_YEAR).all { one.get(it) == other.get(it) }
    return isSame && one.get(Calendar.HOUR_OF_DAY) >= 8 && other.get(Calendar.HOUR_OF_DAY) < 22
  }
}
