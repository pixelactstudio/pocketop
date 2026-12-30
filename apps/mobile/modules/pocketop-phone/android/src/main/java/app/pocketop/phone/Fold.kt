package app.pocketop.phone

import androidx.activity.ComponentActivity
import androidx.lifecycle.lifecycleScope
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import kotlinx.coroutines.launch

/** The fold or hinge in the window of the app, as Android tells of it. */
internal object Fold {
  /** For JavaScript, in dp of the window. Null without a fold, such as on the cover screen. */
  var now: Map<String, Any>? = null
    private set

  /** Ends with the activity. The library only calls when something changes, so it may always listen. */
  fun follow(activity: ComponentActivity) {
    activity.lifecycleScope.launch {
      WindowInfoTracker.getOrCreate(activity).windowLayoutInfo(activity).collect { info ->
        val density = activity.resources.displayMetrics.density.toDouble()
        val next = info.displayFeatures.filterIsInstance<FoldingFeature>().firstOrNull()?.let {
          mapOf(
            "left" to it.bounds.left / density,
            "top" to it.bounds.top / density,
            "right" to it.bounds.right / density,
            "bottom" to it.bounds.bottom / density,
            "vertical" to (it.orientation == FoldingFeature.Orientation.VERTICAL),
            "half" to (it.state == FoldingFeature.State.HALF_OPENED),
          )
        }
        if (next != now) {
          now = next
          PocketopPhoneModule.say("onFold")
        }
      }
    }
  }
}
