package app.pocketop.phone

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
}
