package app.pocketop.phone

import java.util.Calendar
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TurnsTest {
  private val minute = 60_000L
  private val now = 1_766_477_640_000L

  @Test
  fun `reads when the values are as old as was chosen`() {
    assertFalse(Turns.isDue(now - 5 * minute, 15 * minute, now))
    assertTrue(Turns.isDue(now - 15 * minute, 15 * minute, now))
    assertTrue("a turn may come a little early", Turns.isDue(now - 14 * minute, 15 * minute, now))
    assertFalse(Turns.isDue(now - 60 * minute, 180 * minute, now))
    assertTrue("it was never read", Turns.isDue(0, 180 * minute, now))
  }

  @Test
  fun `a new widget is read at once, and the next turn is a whole one after the last`() {
    assertTrue(Turns.isDue(now, 0, now))
    assertEquals(now + 10 * minute, Turns.next(now - 5 * minute, 15 * minute, now))
    assertEquals(now, Turns.next(now - 40 * minute, 15 * minute, now))
    assertEquals(now, Turns.next(0, 15 * minute, now))
  }

  @Test
  fun `a clock that was set back does not stop the readings`() {
    assertTrue(Turns.isDue(now + 60 * minute, 15 * minute, now))
    assertEquals(now, Turns.next(now + 60 * minute, 15 * minute, now))
  }

  @Test
  fun `asks for the alerts every 15 minutes, whatever the widgets do`() {
    for (every in listOf(0L, 15L, 30L, 60L, 180L)) assertEquals(15 * minute, Plan(alerts = true, every * minute).period)
    assertEquals(180 * minute, Plan(alerts = false, 180 * minute).period)
    assertEquals("nothing to do", 0L, Plan(alerts = false, 0).period)
  }

  /** A day of turns: how many there are, and how many of them read the values. */
  private fun day(plan: Plan): Pair<Int, Int> {
    var (read, heard) = now to now
    var (turns, readings) = 0 to 0
    var time = now
    while (plan.period > 0 && time + plan.period <= now + 24 * 60 * minute) {
      time += plan.period
      val readsValues = plan.readsValues(read, time)
      if (!readsValues && !plan.asksForAlerts(heard, time)) continue
      turns++
      heard = time
      if (!readsValues) continue
      readings++
      read = time
    }
    return turns to readings
  }

  @Test
  fun `does both in one turn when both are due`() {
    val chosen = listOf(15L, 30L, 60L, 180L, 0L).map { it * minute }
    assertEquals(listOf(96 to 96, 96 to 48, 96 to 24, 96 to 8, 96 to 0), chosen.map { day(Plan(alerts = true, it)) })
    assertEquals(listOf(96 to 96, 48 to 48, 24 to 24, 8 to 8, 0 to 0), chosen.map { day(Plan(alerts = false, it)) })
  }

  @Test
  fun `the next turn is for what is due first`() {
    val plan = Plan(alerts = true, 60 * minute)
    assertEquals(now + 10 * minute, plan.next(now - 30 * minute, now - 5 * minute, now))
    assertEquals(now + 2 * minute, plan.next(now - 58 * minute, now - 5 * minute, now))
    assertEquals(now + 30 * minute, plan.copy(alerts = false).next(now - 30 * minute, 0, now))
  }

  /** On 23 December at that hour, by the clock of this phone. */
  private fun at(hour: Int, minutes: Int = 0, day: Int = 23): Long =
    Calendar.getInstance().apply { clear() }.apply { set(2025, Calendar.DECEMBER, day, hour, minutes) }.timeInMillis

  private fun late(count: Int, awaited: Long, came: Long, wasSaving: Boolean = false, hasCome: Boolean = true) =
    Turns.late(count, awaited, 15 * minute, came, wasSaving, hasCome)

  @Test
  fun `counts readings that come more than twice as late as chosen`() {
    assertEquals(3, late(2, at(10), at(10, 16)))
    assertEquals("one in time ends it", 0, late(5, at(10), at(10, 15)))
    assertEquals("the app was opened before it came", 2, late(2, at(10), at(10, 5), hasCome = false))
    assertEquals(3, late(2, at(10), at(11), hasCome = false))
  }

  @Test
  fun `says how long nothing had come, without the night`() {
    assertEquals(4 * 60 * minute, Turns.gap(at(9), at(13)))
    assertEquals("read before 8", 2 * 60 * minute, Turns.gap(at(7), at(10)))
    assertEquals("read in the evening", 60 * minute, Turns.gap(at(21, day = 22), at(9)))
    assertEquals("never read", 60 * minute, Turns.gap(0, at(9)))
  }

  @Test
  fun `a night, another day or the battery saver says nothing`() {
    assertEquals("before 8", 2, late(2, at(7, 50), at(9)))
    assertEquals("after 22", 2, late(2, at(21, 30), at(22, 10)))
    assertEquals("a whole night", 2, late(2, at(21), at(9, day = 24)))
    assertEquals(2, late(2, at(10), at(12), wasSaving = true))
    assertEquals("nothing was awaited yet", 0, late(0, 0, at(12)))
  }
}
