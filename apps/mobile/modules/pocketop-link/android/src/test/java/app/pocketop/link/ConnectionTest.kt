package app.pocketop.link

import java.io.File
import java.security.MessageDigest
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ConnectionTest {
  private val nonce = ByteArray(32) { it.toByte() }
  private val server = MockWebServer()

  /** Everything both sides noticed, in order. */
  private val log = LinkedBlockingQueue<String>()

  /** Has a wrong name and expired in 1970, like nothing a browser would accept. */
  private val machine = HeldCertificate.Builder().commonName("elsewhere").validityInterval(0, 1).build()

  @After
  fun stop() = server.shutdown()

  private fun fingerprint(held: HeldCertificate): ByteArray =
    MessageDigest.getInstance("SHA-256").digest(held.certificate.encoded)

  private fun serve(
    tls: HandshakeCertificates?,
    challenge: String?,
    response: MockResponse = MockResponse(),
    reply: (WebSocket) -> Unit = { it.send("welcome") },
  ) {
    if (tls != null) server.useHttps(tls.sslSocketFactory(), false)
    server.enqueue(
      response.withWebSocketUpgrade(
        object : WebSocketListener() {
          override fun onOpen(webSocket: WebSocket, response: Response) {
            if (challenge != null) webSocket.send(challenge)
          }

          override fun onMessage(webSocket: WebSocket, text: String) {
            log.put("machine got $text")
            reply(webSocket)
          }
        }
      )
    )
    server.start()
  }

  private fun identity(held: HeldCertificate) = HandshakeCertificates.Builder().heldCertificate(held).build()

  private fun challenge(version: Int = 1) =
    """{"type":"challenge","version":$version,"nonce":"${encode(nonce)}"}"""

  private var answered: Pair<ByteArray, ByteArray>? = null

  private fun connect(pinned: ByteArray, patienceSeconds: Long = 10) = Connection(
    server.hostName,
    server.port,
    pinned,
    answer = { nonce, seen ->
      answered = nonce to seen
      "answer"
    },
    received = { log.put("app got $it") },
    ended = { log.put("ended: $it") },
    patienceSeconds = patienceSeconds,
  ).apply { open() }

  /** Waits longer than a connection does. */
  private fun next(): String? = log.poll(20, TimeUnit.SECONDS)

  @Test
  fun `the pinned certificate is enough`() {
    serve(identity(machine), challenge())
    val connection = connect(fingerprint(machine))
    assertEquals("machine got answer", next())
    assertEquals("app got welcome", next())
    assertArrayEquals(nonce, answered!!.first)
    assertArrayEquals(fingerprint(machine), answered!!.second)
    val request = server.takeRequest()
    // The agent turns away everything that looks like a browser.
    assertNull(request.getHeader("Origin"))
    assertNull("must not offer compression", request.getHeader("Sec-WebSocket-Extensions"))
    connection.send("more")
    assertEquals("machine got more", next())
    connection.close()
  }

  @Test
  fun `another certificate is refused before anything is sent`() {
    serve(identity(HeldCertificate.Builder().build()), challenge())
    connect(fingerprint(machine))
    assertEquals("ended: certificate", next())
    assertNull(answered)
    assertEquals(0, server.requestCount)
  }

  @Test
  fun `a certificate issued by the pinned one is refused`() {
    val issuer = HeldCertificate.Builder().certificateAuthority(0).build()
    val issued = HeldCertificate.Builder().signedBy(issuer).build()
    val tls = HandshakeCertificates.Builder().heldCertificate(issued, issuer.certificate).build()
    serve(tls, challenge())
    connect(fingerprint(issuer))
    assertEquals("ended: certificate", next())
  }

  @Test
  fun `there is no fallback to cleartext`() {
    serve(null, challenge())
    // Both sides wait for the other one to say something they understand.
    connect(fingerprint(machine), patienceSeconds = 2)
    assertEquals("ended: network", next())
    assertNull(answered)
  }

  @Test
  fun `a machine that stays silent is given up`() {
    serve(identity(machine), challenge = null)
    connect(fingerprint(machine), patienceSeconds = 2)
    assertEquals("ended: network", next())
  }

  @Test
  fun `a message that gets too long ends the connection`() {
    // More than the limit, and less than what the test server can queue.
    serve(identity(machine), challenge()) { it.send("x".repeat(9 shl 20)) }
    connect(fingerprint(machine))
    assertEquals("machine got answer", next())
    assertEquals("ended: protocol", next())
  }

  @Test
  fun `many messages in a row may be longer than one`() {
    serve(identity(machine), challenge()) { socket -> repeat(3) { socket.send("x".repeat(5 shl 20)) } }
    val connection = connect(fingerprint(machine))
    assertEquals("machine got answer", next())
    repeat(3) { assertEquals(5 shl 20, next()!!.removePrefix("app got ").length) }
    connection.close()
  }

  @Test
  fun `messages wait until the app has room`() {
    serve(identity(machine), challenge()) { socket -> repeat(6) { socket.send("$it") } }
    val connection = connect(fingerprint(machine))
    assertEquals("machine got answer", next())
    repeat(4) { assertEquals("app got $it", next()) }
    assertNull(log.poll(1, TimeUnit.SECONDS))
    connection.handled()
    assertEquals("app got 4", next())
    connection.close()
  }

  @Test
  fun `compression is refused when the machine insists`() {
    serve(
      identity(machine),
      challenge(),
      MockResponse().setHeader("Sec-WebSocket-Extensions", "permessage-deflate"),
    )
    connect(fingerprint(machine))
    assertEquals("ended: protocol", next())
    assertNull(answered)
  }

  @Test
  fun `only a proper challenge is signed`() {
    serve(identity(machine), """{"type":"challenge","version":1,"nonce":"AAAA"}""")
    connect(fingerprint(machine))
    assertEquals("ended: protocol", next())
    assertNull(answered)
  }

  @Test
  fun `a newer protocol is reported as such`() {
    serve(identity(machine), challenge(version = 2))
    connect(fingerprint(machine))
    assertEquals("ended: version", next())
    assertNull(answered)
  }

  @Test
  fun `agrees with the agent`() {
    val vectors = JSONObject(File(System.getProperty("vectors")!!).readText())
    fun bytes(name: String, of: JSONObject = vectors) = decode(of.getString(name))!!

    val certificate = CertificateFactory.getInstance("X.509")
      .generateCertificate(bytes("certificate").inputStream()) as X509Certificate
    Pin(bytes("fingerprint")).checkServerTrusted(arrayOf(certificate), "UNKNOWN")

    for (type in listOf("pair", "hello")) {
      val expected = bytes("signedBytes", vectors.getJSONObject(type))
      assertArrayEquals(expected, signedBytes(type, bytes("nonce"), bytes("fingerprint")))
    }
  }

  @Test
  fun `base64url has no padding and both alphabets work`() {
    val bytes = byteArrayOf(-5, -1, -65, 0)
    assertEquals("-_-_AA", encode(bytes))
    assertArrayEquals(bytes, decode("-_-_AA"))
  }
}
