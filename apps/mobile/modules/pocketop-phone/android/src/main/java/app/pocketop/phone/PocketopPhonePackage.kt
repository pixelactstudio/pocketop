package app.pocketop.phone

import android.app.Activity
import android.app.Application
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import androidx.activity.ComponentActivity
import app.pocketop.phone.widgets.Widgets
import expo.modules.core.interfaces.ApplicationLifecycleListener
import expo.modules.core.interfaces.Package
import expo.modules.core.interfaces.ReactActivityLifecycleListener

/**
 * Whether the activity was last destroyed to start anew, such as for another density on the other
 * screen of a foldable, and not because the app ended.
 */
internal object Restart {
  var turned = false

  /** True once after it. */
  fun take() = turned.also { turned = false }
}

/** What has to be there before JavaScript. Expo finds it by its name. */
class PocketopPhonePackage : Package {
  override fun createApplicationLifecycleListeners(context: Context): List<ApplicationLifecycleListener> = listOf(
    object : ApplicationLifecycleListener {
      override fun onCreate(application: Application) {
        Lock.attach(application)
        Updater.resume(application)
      }

      /** Such as the dark theme of the phone. Android does not redraw widgets for that. */
      override fun onConfigurationChanged(newConfig: Configuration) = Widgets.updateAfter(context.applicationContext)
    }
  )

  /**
   * After Android ended the process, it makes the activity again with the link from before, and then
   * hands over the one that was tapped, before JavaScript listens. The router asks the activity for
   * its link when it starts, so that has to be the newest.
   */
  override fun createReactActivityLifecycleListeners(activityContext: Context): List<ReactActivityLifecycleListener> = listOf(
    object : ReactActivityLifecycleListener {
      override fun onCreate(activity: Activity?, savedInstanceState: Bundle?) {
        (activity as? ComponentActivity)?.let(Fold::follow)
      }

      override fun onNewIntent(intent: Intent?): Boolean {
        if (intent != null) (activityContext as? Activity)?.intent = intent
        return false
      }

      override fun onResume(activity: Activity?) {
        Reading.opened(activityContext.applicationContext)
        Updater.opened(activityContext.applicationContext)
      }

      override fun onDestroy(activity: Activity?) {
        Restart.turned = activity?.isChangingConfigurations == true
      }
    }
  )
}
