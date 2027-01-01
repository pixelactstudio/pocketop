package app.pocketop.phone

import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.Uri
import java.net.InetAddress

/** Whether Tailscale is connected on this phone, as far as it counts for this app. */
internal object Tailnet {
  private const val APP = "com.tailscale.ipn"

  private fun manager(context: Context) = context.getSystemService(ConnectivityManager::class.java)

  /** Some mobile networks give out addresses of the same range, so it also has to be a VPN. */
  fun isOn(context: Context): Boolean {
    val manager = manager(context)
    val network = manager.activeNetwork ?: return false
    if (manager.getNetworkCapabilities(network)?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) != true) return false
    return manager.getLinkProperties(network)?.linkAddresses.orEmpty().any { isTailscale(it.address) }
  }

  /** 100.64.0.0/10 and fd7a:115c:a1e0::/48, like `placeOf` in packages/client. */
  fun isTailscale(address: InetAddress): Boolean {
    val bytes = address.address.map { it.toInt() and 0xff }
    return if (bytes.size == 4) {
      bytes[0] == 100 && bytes[1] in 64..127
    } else {
      bytes.take(6) == listOf(0xfd, 0x7a, 0x11, 0x5c, 0xa1, 0xe0)
    }
  }

  /** Calls for each change of the network, also for those that change nothing here. */
  fun follow(context: Context, changed: () -> Unit): () -> Unit {
    val callback = object : ConnectivityManager.NetworkCallback() {
      override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) = changed()
      override fun onLost(network: Network) = changed()
    }
    manager(context).registerDefaultNetworkCallback(callback)
    return { manager(context).unregisterNetworkCallback(callback) }
  }

  /** The Tailscale app, or where to get it. */
  fun open(context: Context) {
    val intent = context.packageManager.getLaunchIntentForPackage(APP)
      ?: Intent(Intent.ACTION_VIEW, Uri.parse("https://tailscale.com/download/android"))
    context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
  }
}
