package app.pocketop.phone

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LockStateTest {
  private var now = 5_000L
  private val state = LockState { now }

  private fun away(milliseconds: Long, asks: Boolean = true): Boolean {
    state.leave()
    now += milliseconds
    return state.comeBack(asks)
  }

  @Test
  fun `is locked from the start on`() {
    state.start(asks = true)
    assertTrue(state.isLocked)
    assertFalse("nothing was left yet", state.comeBack(asks = true))
    state.shown()
    state.unlock()
    assertFalse(state.isLocked || state.isShown)
  }

  @Test
  fun `asks again after more than a minute`() {
    state.start(asks = true)
    state.unlock()
    assertFalse(away(LockState.PATIENCE_MS))
    assertFalse(state.isLocked)
    assertTrue(away(LockState.PATIENCE_MS + 1))
    assertTrue(state.isLocked)
    assertFalse("the page is not there yet", state.isShown)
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
