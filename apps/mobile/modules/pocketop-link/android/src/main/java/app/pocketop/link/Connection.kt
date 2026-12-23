package app.pocketop.link

import java.io.IOException
import java.net.Proxy
import java.security.SecureRandom
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLContext
import okhttp3.ConnectionSpec
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.AsyncTimeout
import okio.ByteString
import okio.ByteString.Companion.decodeBase64
import okio.ByteString.Companion.toByteString
import org.json.JSONObject

/** What the device signs to prove who it is. See docs/protocol.md. */
internal fun signedBytes(type: String, nonce: ByteArray, fingerprint: ByteArray): ByteArray =
  "pocketop-v1".toByteArray() + byteArrayOf(0) + type.toByteArray() + byteArrayOf(0) + nonce + fingerprint

internal fun encode(bytes: ByteArray): String = bytes.toByteString().base64Url().trimEnd('=')

internal fun decode(text: String): ByteArray? = text.decodeBase64()?.toByteArray()

/** Why a connection ended, as far as the app can tell the user something useful about it. */
internal class Refusal(val reason: String) : IOException(reason)

/**
 * One WebSocket to a machine. It answers the challenge by itself and passes on every message
 * after that. [ended] is called once, unless [close] was called before.
 */
internal class Connection(
  host: String,
  port: Int,
  fingerprint: ByteArray,
  /** Turns the nonce and the fingerprint of the certificate in use into a `pair` or `hello`. */
  private val answer: (nonce: ByteArray, seen: ByteArray) -> String,
  private val received: (text: String) -> Unit,
  private val ended: (reason: String) -> Unit,
  /** For everything until the challenge is here: the network, TLS and the machine. */
  patienceSeconds: Long = 10,
) : WebSocketListener() {
  private val url = HttpUrl.Builder().scheme("https").host(host).port(port).addPathSegment("v1").build()
  private val pin = Pin(fingerprint)
  private val allowance = Allowance(MAX_HANDSHAKE)
  private var answered = false

  /** Holds back what the app has no time for, so that it does not pile up in memory. */
  private val room = Semaphore(MAX_WAITING)

  private val patience = object : AsyncTimeout() {
    override fun timedOut() {
      socket?.cancel()
    }
  }.apply { timeout(patienceSeconds, TimeUnit.SECONDS) }

  @Volatile
  private var closed = false

  @Volatile
  private var socket: WebSocket? = null

  fun open() {
    val tls = SSLContext.getInstance("TLS").apply { init(null, arrayOf(pin), SecureRandom()) }
    patience.enter()
    socket = client.newBuilder()
      .sslSocketFactory(LimitedSockets(tls.socketFactory, allowance), pin)
      .hostnameVerifier(pin)
      .build()
      .newWebSocket(Request.Builder().url(url).build(), this)
  }

  fun send(text: String): Boolean = socket?.send(text) ?: false

  /** The app is done with one message. */
  fun handled() = room.release()

  fun close() {
    closed = true
    socket?.cancel()
    // It may be waiting for room.
    room.release()
  }

  override fun onOpen(webSocket: WebSocket, response: Response) {
    // Not offered, but OkHttp would accept it.
    if (response.header(EXTENSIONS) != null) throw Refusal("protocol")
  }

  override fun onMessage(webSocket: WebSocket, text: String) {
    allowance.renew(MAX_MESSAGE)
    if (answered) {
      room.acquire()
      if (!closed) received(text)
      return
    }
    patience.exit()
    val challenge = runCatching { JSONObject(text) }.getOrNull() ?: throw Refusal("protocol")
    if (challenge.optString("type") != "challenge") throw Refusal("protocol")
    if (challenge.optInt("version") != 1) throw Refusal("version")
    val nonce = decode(challenge.optString("nonce"))?.takeIf { it.size == 32 } ?: throw Refusal("protocol")
    val seen = pin.seen ?: throw Refusal("certificate")
    webSocket.send(answer(nonce, seen))
    answered = true
  }

  override fun onMessage(webSocket: WebSocket, bytes: ByteString) {
    throw Refusal("protocol")
  }

  override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
    webSocket.close(1000, null)
    end("network")
  }

  /** Also gets what [onMessage] throws. */
  override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
    end(
      when {
        pin.refused -> "certificate"
        t is Refusal -> t.reason
        t is IOException -> "network"
        // The Keystore could not create the key or sign with it.
        else -> "key"
      }
    )
  }

  private fun end(reason: String) {
    if (closed) return
    closed = true
    ended(reason)
  }

  private companion object {
    /** Bytes for the HTTP response and the challenge. */
    const val MAX_HANDSHAKE = 64 shl 10
    const val MAX_MESSAGE = 8 shl 20
    const val MAX_WAITING = 4
    const val EXTENSIONS = "Sec-WebSocket-Extensions"

    /** Shares its threads with all connections. Each one adds its own certificate check. */
    val client: OkHttpClient = OkHttpClient.Builder()
      .connectionSpecs(listOf(ConnectionSpec.MODERN_TLS))
      .followRedirects(false)
      .followSslRedirects(false)
      .retryOnConnectionFailure(false)
      .proxy(Proxy.NO_PROXY)
      .pingInterval(20, TimeUnit.SECONDS)
      // OkHttp offers compression by itself. A small compressed message can get endless.
      .addInterceptor { it.proceed(it.request().newBuilder().removeHeader(EXTENSIONS).build()) }
      .build()
  }
}
