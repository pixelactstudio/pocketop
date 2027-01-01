package app.pocketop.phone

import java.net.InetAddress
import org.junit.Assert.assertEquals
import org.junit.Test

class TailnetTest {
  @Test
  fun `knows the addresses of Tailscale`() {
    val expected = mapOf(
      "100.64.0.1" to true,
      "100.127.255.254" to true,
      "fd7a:115c:a1e0::1" to true,
      "100.63.0.1" to false,
      "100.128.0.1" to false,
      "192.168.1.20" to false,
      "fd7a:115c:a1e1::1" to false,
      "fe80::1" to false,
    )
    assertEquals(expected, expected.mapValues { (address) -> Tailnet.isTailscale(InetAddress.getByName(address)) })
  }
}
