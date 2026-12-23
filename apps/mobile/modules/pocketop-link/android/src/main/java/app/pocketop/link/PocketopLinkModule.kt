package app.pocketop.link

import android.os.Build
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import java.util.concurrent.ConcurrentHashMap
import org.json.JSONObject

/** The interface for JavaScript. The types and their meaning are in index.ts of this module. */
class PocketopLinkModule : Module() {
  private val connections = ConcurrentHashMap<Int, Connection>()

  override fun definition() = ModuleDefinition {
    Name("PocketopLink")

    Events("onMessage", "onClosed")

    Function("open") { id: Int, host: String, port: Int, fingerprint: String, key: String, device: String?, code: String? ->
      val connection = Connection(
        host,
        port,
        requireNotNull(decode(fingerprint)) { "the fingerprint is not base64" },
        answer = { nonce, seen ->
          if (code != null) pair(key, code, nonce, seen) else hello(key, device.orEmpty(), nonce, seen)
        },
        received = { text -> sendEvent("onMessage", mapOf("id" to id, "text" to text)) },
        ended = { reason ->
          connections.remove(id)
          sendEvent("onClosed", mapOf("id" to id, "reason" to reason))
        },
      )
      connections[id] = connection
      connection.open()
    }

    Function("send") { id: Int, text: String ->
      connections[id]?.send(text) ?: false
    }

    Function("handled") { id: Int ->
      connections[id]?.handled()
    }

    Function("close") { id: Int ->
      connections.remove(id)?.close()
    }

    AsyncFunction("deleteKey") { key: String ->
      Keys.delete(key)
    }

    OnDestroy {
      connections.values.forEach { it.close() }
      connections.clear()
    }
  }

  private fun pair(key: String, code: String, nonce: ByteArray, seen: ByteArray) = JSONObject()
    .put("type", "pair")
    .put("code", code)
    .put("publicKey", encode(Keys.publicKey(key)))
    .put("name", Build.MODEL.take(64))
    .put("signature", encode(Keys.sign(key, signedBytes("pair", nonce, seen))))
    .toString()

  private fun hello(key: String, device: String, nonce: ByteArray, seen: ByteArray) = JSONObject()
    .put("type", "hello")
    .put("device", device)
    .put("signature", encode(Keys.sign(key, signedBytes("hello", nonce, seen))))
    .toString()
}
