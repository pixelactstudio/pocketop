package app.pocketop.link

import java.security.MessageDigest
import java.security.cert.Certificate
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.SSLSession
import javax.net.ssl.X509TrustManager

/**
 * Accepts exactly one certificate, known by the SHA-256 of its DER bytes. Nothing else counts:
 * not the name, the issuer or the dates, and not the certificates that the system trusts.
 *
 * Belongs to one connection.
 */
internal class Pin(private val fingerprint: ByteArray) : X509TrustManager, HostnameVerifier {
  init {
    require(fingerprint.size == 32) { "a SHA-256 fingerprint has 32 bytes" }
  }

  /** The other end showed a different certificate. */
  @Volatile
  var refused = false
    private set

  /** Fingerprint of the certificate in the finished TLS session. */
  @Volatile
  var seen: ByteArray? = null
    private set

  override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
    if (accept(chain?.firstOrNull()) == null) {
      throw CertificateException("not the certificate from the pairing")
    }
  }

  override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
    throw CertificateException("this is a client")
  }

  override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()

  /** OkHttp calls this after each handshake, also when TLS resumed a session and skipped the check above. */
  override fun verify(hostname: String?, session: SSLSession): Boolean {
    seen = accept(session.peerCertificates.firstOrNull())
    return seen != null
  }

  private fun accept(certificate: Certificate?): ByteArray? {
    val actual = certificate?.let { MessageDigest.getInstance("SHA-256").digest(it.encoded) }
    if (actual != null && MessageDigest.isEqual(actual, fingerprint)) return actual
    refused = true
    return null
  }
}
