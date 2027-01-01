package app.pocketop.phone

import android.content.pm.PackageInstaller
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class ReleaseTest {
  private val sum = "9c9265cf".repeat(8)

  @Test
  fun `finds the checksum of the app`() {
    val sums = "${"0".repeat(64)}  pocketop-amd64.deb\n$sum  pocketop-android.apk\n"
    assertEquals(sum, Release.sumOf(sums, "pocketop-android.apk"))
    assertEquals(sum, Release.sumOf("${sum.uppercase()} *pocketop-android.apk\r\n", "pocketop-android.apk"))
    assertNull(Release.sumOf("$sum  pocketop-amd64.deb\n", "pocketop-android.apk"))
    assertNull(Release.sumOf("$sum  pocketop-android.apk.idsig\n", "pocketop-android.apk"))
    assertNull(Release.sumOf("${sum.drop(1)}  pocketop-android.apk\n", "pocketop-android.apk"))
    assertNull(Release.sumOf("Not Found", "pocketop-android.apk"))
  }

  @Test
  fun `takes only a version that can stand in an address`() {
    assertTrue(Release.isVersion("0.1.0"))
    assertTrue(Release.isVersion("1.2.3-nightly.20261225"))
    assertTrue(Release.isVersion("1.2.3-nightly.20261225.11"))
    for (other in listOf("", "1.2", "v1.2.3", "1.2.3/..", "1.2.3-rc.1", "1.2.3-nightly.20261225.", "01.2.3", "1.2.3\n")) {
      assertFalse(other, Release.isVersion(other))
    }
  }

  @Test
  fun `has all nightly builds in one release`() {
    assertEquals("v0.2.0", Release.tagOf("0.2.0"))
    assertEquals("nightly", Release.tagOf("0.2.1-nightly.20261228.11"))
  }

  @Test
  fun `reads no more than it was told`() {
    assertEquals("abc", Release.read("abc".byteInputStream(), 3))
    assertThrows(Release.Failed::class.java) { Release.read("abcd".byteInputStream(), 3) }
  }

  @Test
  fun `names what went wrong`() {
    assertNull(Release.problemOf(PackageInstaller.STATUS_SUCCESS))
    assertEquals("cancelled", Release.problemOf(PackageInstaller.STATUS_FAILURE_ABORTED))
    assertEquals("blocked", Release.problemOf(PackageInstaller.STATUS_FAILURE_BLOCKED))
    assertEquals("signature", Release.problemOf(PackageInstaller.STATUS_FAILURE_CONFLICT))
    assertEquals("space", Release.problemOf(PackageInstaller.STATUS_FAILURE_STORAGE))
    assertEquals("failed", Release.problemOf(PackageInstaller.STATUS_FAILURE_INVALID))
  }

  @Test
  fun `the sum of a file is written like in a SHA256SUMS`() {
    val file = java.io.File.createTempFile("pocketop", null)
    try {
      file.writeText("abc")
      assertEquals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", Release.sha256(file))
    } finally {
      file.delete()
    }
  }
}
