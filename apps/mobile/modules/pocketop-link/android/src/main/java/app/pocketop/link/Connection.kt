package app.pocketop.link

import java.io.IOException
import java.net.Proxy
import java.security.SecureRandom
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLContext
import okhttp3.ConnectionSpec
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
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
internal class Refusal(val reason: String) : Exception(reason)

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
) : WebSocketListener() {
  private val url = HttpUrl.Builder().scheme("https").host(host).port(port).addPathSegment("v1").build()
  private val pin = Pin(fingerprint)
  private var answered = false

  @Volatile
  private var closed = false

  @Volatile
  private var socket: WebSocket? = null

  fun open() {
    val tls = SSLContext.getInstance("TLS").apply { init(null, arrayOf(pin), SecureRandom()) }
    socket = client.newBuilder()
      .sslSocketFactory(tls.socketFactory, pin)
      .hostnameVerifier(pin)
      .build()
      .newWebSocket(Request.Builder().url(url).build(), this)
  }

  fun send(text: String): Boolean = socket?.send(text) ?: false

  fun close() {
    closed = true
    socket?.cancel()
  }

  override fun onMessage(webSocket: WebSocket, text: String) {
    if (closed) return
    if (answered) {
      // shortcut: OkHttp has read the whole message by now, so this only protects the app from
      // parsing it. Enough while only a paired machine can get here.
      if (text.length > MAX_MESSAGE) throw Refusal("protocol")
      received(text)
      return
    }
    if (text.length > MAX_CHALLENGE) throw Refusal("protocol")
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
    const val MAX_CHALLENGE = 4 shl 10
    const val MAX_MESSAGE = 8 shl 20

    /** Shares its threads with all connections. Each one adds its own certificate check. */
    val client: OkHttpClient = OkHttpClient.Builder()
      .connectionSpecs(listOf(ConnectionSpec.MODERN_TLS))
      .followRedirects(false)
      .followSslRedirects(false)
      .retryOnConnectionFailure(false)
      .proxy(Proxy.NO_PROXY)
      .connectTimeout(8, TimeUnit.SECONDS)
      .pingInterval(20, TimeUnit.SECONDS)
      .build()
  }
}
