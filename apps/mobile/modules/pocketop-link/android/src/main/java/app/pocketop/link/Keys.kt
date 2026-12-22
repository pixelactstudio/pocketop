package app.pocketop.link

import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.ProviderException
import java.security.Signature
import java.security.spec.ECGenParameterSpec

/** ECDSA P-256 keys that never leave the Android Keystore. One per machine. */
internal object Keys {
  private const val STORE = "AndroidKeyStore"

  /** The public key as an uncompressed point. Creates the key if there is none of that name. */
  fun publicKey(name: String): ByteArray {
    val encoded = store().getCertificate(name)?.publicKey?.encoded ?: create(name)
    // The X.509 form of a P-256 key ends with the point.
    val point = encoded.copyOfRange(encoded.size - 65, encoded.size)
    check(point[0] == 4.toByte()) { "unexpected format of the public key" }
    return point
  }

  private fun create(name: String): ByteArray = try {
    generate(name, strongBox = true)
  } catch (_: ProviderException) {
    // Many devices have no StrongBox. The key is then in the regular secure hardware.
    generate(name, strongBox = false)
  }

  private fun generate(name: String, strongBox: Boolean): ByteArray {
    val spec = KeyGenParameterSpec.Builder(name, KeyProperties.PURPOSE_SIGN)
      .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
      .setDigests(KeyProperties.DIGEST_SHA256)
    if (strongBox && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) spec.setIsStrongBoxBacked(true)
    val generator = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, STORE)
    generator.initialize(spec.build())
    return generator.generateKeyPair().public.encoded
  }

  /** DER encoded signature. */
  fun sign(name: String, bytes: ByteArray): ByteArray {
    val key = store().getKey(name, null) as? PrivateKey ?: throw Refusal("key")
    return Signature.getInstance("SHA256withECDSA").run {
      initSign(key)
      update(bytes)
      sign()
    }
  }

  fun delete(name: String) = store().deleteEntry(name)

  private fun store(): KeyStore = KeyStore.getInstance(STORE).apply { load(null) }
}
