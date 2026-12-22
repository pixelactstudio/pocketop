package app.pocketop.link

import java.io.FilterInputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.Socket
import javax.net.ssl.HandshakeCompletedListener
import javax.net.ssl.SSLSession
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory

/** How many bytes the other end may still send before a message has to be complete. */
internal class Allowance(private var left: Int) {
  fun spend(count: Int) {
    left -= count
    if (left < 0) throw Refusal("protocol")
  }

  /** A message is complete. The next one may have this many. */
  fun renew(bytes: Int) {
    left = bytes
  }
}

/**
 * OkHttp collects a message in memory for as long as the other end keeps sending. So the limit is
 * below OkHttp. It is above TLS, because the TLS of Android does not read through the streams of
 * the socket that it gets.
 */
internal class LimitedSockets(
  private val sockets: SSLSocketFactory,
  private val allowance: Allowance,
) : SSLSocketFactory() {
  /** The only one that OkHttp uses. */
  override fun createSocket(socket: Socket, host: String, port: Int, autoClose: Boolean): Socket =
    LimitedSocket(sockets.createSocket(socket, host, port, autoClose) as SSLSocket, allowance)

  override fun getDefaultCipherSuites(): Array<String> = sockets.defaultCipherSuites
  override fun getSupportedCipherSuites(): Array<String> = sockets.supportedCipherSuites

  override fun createSocket(host: String, port: Int): Socket = throw UnsupportedOperationException()
  override fun createSocket(host: InetAddress, port: Int): Socket = throw UnsupportedOperationException()
  override fun createSocket(host: String, port: Int, localHost: InetAddress, localPort: Int): Socket =
    throw UnsupportedOperationException()
  override fun createSocket(address: InetAddress, port: Int, localAddress: InetAddress, localPort: Int): Socket =
    throw UnsupportedOperationException()
}

/** Passes everything on to [socket], and counts what comes in. */
private class LimitedSocket(private val socket: SSLSocket, private val allowance: Allowance) : SSLSocket() {
  override fun getInputStream(): InputStream = object : FilterInputStream(socket.inputStream) {
    override fun read(): Int = super.read().also { if (it >= 0) allowance.spend(1) }

    override fun read(target: ByteArray, offset: Int, length: Int): Int =
      super.read(target, offset, length).also { if (it > 0) allowance.spend(it) }
  }

  override fun getOutputStream(): OutputStream = socket.outputStream
  override fun close() = socket.close()
  override fun isClosed(): Boolean = socket.isClosed
  override fun isConnected(): Boolean = socket.isConnected
  override fun isInputShutdown(): Boolean = socket.isInputShutdown
  override fun isOutputShutdown(): Boolean = socket.isOutputShutdown
  override fun getSoTimeout(): Int = socket.soTimeout
  override fun setSoTimeout(timeout: Int) = socket.setSoTimeout(timeout)

  override fun startHandshake() = socket.startHandshake()
  override fun getSession(): SSLSession = socket.session
  override fun getSupportedCipherSuites(): Array<String> = socket.supportedCipherSuites
  override fun getEnabledCipherSuites(): Array<String> = socket.enabledCipherSuites
  override fun setEnabledCipherSuites(suites: Array<String>) = socket.setEnabledCipherSuites(suites)
  override fun getSupportedProtocols(): Array<String> = socket.supportedProtocols
  override fun getEnabledProtocols(): Array<String> = socket.enabledProtocols
  override fun setEnabledProtocols(protocols: Array<String>) = socket.setEnabledProtocols(protocols)
  override fun getUseClientMode(): Boolean = socket.useClientMode
  override fun setUseClientMode(mode: Boolean) = socket.setUseClientMode(mode)
  override fun getNeedClientAuth(): Boolean = socket.needClientAuth
  override fun setNeedClientAuth(need: Boolean) = socket.setNeedClientAuth(need)
  override fun getWantClientAuth(): Boolean = socket.wantClientAuth
  override fun setWantClientAuth(want: Boolean) = socket.setWantClientAuth(want)
  override fun getEnableSessionCreation(): Boolean = socket.enableSessionCreation
  override fun setEnableSessionCreation(flag: Boolean) = socket.setEnableSessionCreation(flag)
  override fun addHandshakeCompletedListener(listener: HandshakeCompletedListener) =
    socket.addHandshakeCompletedListener(listener)
  override fun removeHandshakeCompletedListener(listener: HandshakeCompletedListener) =
    socket.removeHandshakeCompletedListener(listener)
}
