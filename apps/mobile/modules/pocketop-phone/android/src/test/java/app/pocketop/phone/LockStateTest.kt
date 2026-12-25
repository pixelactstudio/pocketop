package app.pocketop.phone

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LockStateTest {
  private var now = 5_000L
  private val state = LockState { now }

  private val minute = 60_000L

  private fun away(milliseconds: Long, asks: Boolean = true, patience: Long = minute): Boolean {
    state.leave()
    now += milliseconds
    return state.comeBack(asks, patience)
  }

  @Test
  fun `is locked from the start on`() {
    state.start(asks = true)
    assertTrue(state.isLocked)
    assertFalse("nothing was left yet", state.comeBack(asks = true, minute))
    state.shown()
    state.unlock()
    assertFalse(state.isLocked || state.isShown)
  }

  @Test
  fun `asks again after a minute`() {
    state.start(asks = true)
    state.unlock()
    assertFalse(away(minute - 1))
    assertFalse(state.isLocked)
    assertTrue(away(minute))
    assertTrue(state.isLocked)
    assertFalse("the page is not there yet", state.isShown)
  }

  @Test
  fun `asks as soon or as late as was chosen`() {
    state.start(asks = true)
    state.unlock()
    assertFalse(away(59 * minute, patience = 60 * minute))
    assertTrue(away(60 * minute, patience = 60 * minute))
    state.unlock()
    assertTrue("at once", away(0, patience = 0))
  }

  @Test
  fun `the way back from the question of Android does not lock again`() {
    state.start(asks = true)
    state.shown()
    state.leave()
    now += 5_000
    state.unlock()
    assertFalse(state.comeBack(asks = true, patience = 0))
    assertFalse(state.isLocked)
  }

  @Test
  fun `the time away counts once`() {
    state.start(asks = true)
    state.unlock()
    assertFalse(away(10))
    now += 60 * minute
    assertFalse("the app was open all the time", state.comeBack(asks = true, minute))
  }

  @Test
  fun `stays locked however short somebody leaves`() {
    state.start(asks = true)
    state.shown()
    assertFalse(away(10))
    assertTrue(state.isLocked && state.isShown)
  }

  @Test
  fun `a new start asks at once`() {
    state.start(asks = true)
    state.unlock()
    state.leave()
    state.start(asks = true)
    assertTrue(state.isLocked)
  }

  @Test
  fun `never asks while it is off`() {
    state.start(asks = false)
    assertFalse(away(1_000_000, asks = false))
    state.shown()
    assertFalse(state.isLocked || state.isShown)
  }
}
