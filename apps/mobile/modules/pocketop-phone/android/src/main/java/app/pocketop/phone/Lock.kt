package app.pocketop.phone

import android.app.Activity
import android.app.Application
import android.app.Dialog
import android.app.KeyguardManager
import android.content.Context
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.WindowManager.LayoutParams.FLAG_SECURE
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_WEAK
import androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import com.facebook.react.ReactActivity

/** Whether the app is locked. The time away is measured here, and not in JavaScript, which can sleep. */
internal class LockState(private val now: () -> Long) {
  var isLocked = false
    private set

  /** The page of the lock stands in front of everything. */
  var isShown = false
    private set

  private var left: Long? = null

  /** The app starts. A new activity counts as that, also when the process was still there. */
  fun start(asks: Boolean) {
    isLocked = asks
    isShown = false
    left = null
  }

  fun leave() {
    left = now()
  }

  /** True when it is locked from this moment on. `patience` is how long it may be away. */
  fun comeBack(asks: Boolean, patience: Long): Boolean {
    val away = now() - (left ?: return false)
    left = null
    if (isLocked || !asks || away < patience) return false
    isLocked = true
    isShown = false
    return true
  }

  fun shown() {
    isShown = isLocked
  }

  /** Also counts as coming back: the question of Android can cover the app like another one. */
  fun unlock() {
    isLocked = false
    isShown = false
    left = null
  }
}

/**
 * The lock with the fingerprint. JavaScript draws its page, src/ui/locked.tsx. Android shows the
 * last picture of the app before JavaScript has done anything, so a cover hides that picture: it
 * comes when the app leaves the screen, and goes when the app is not locked or the page is there.
 */
internal object Lock : Application.ActivityLifecycleCallbacks {
  private val state = LockState(SystemClock::elapsedRealtime)
  private lateinit var prefs: Prefs
  private lateinit var keyguard: KeyguardManager
  private var cover: Dialog? = null
  private var isRecreated = false

  /** This activity came after one that went down to start anew, as for another density. */
  private var turned = false

  /**
   * How many links were handed to the app. Pages that were saved before one of them must not be put
   * back over it, whether the old activity got it or the new one.
   */
  var links = 0

  /** True once after the activity was started anew. */
  fun takeTurned() = turned.also { turned = false }

  /** What waits for the answer of the person. */
  private var asking: ((Boolean) -> Unit)? = null

  /** For JavaScript, which asks from its own thread. */
  @Volatile
  var isLocked = false
    private set

  fun attach(application: Application) {
    prefs = Prefs(application)
    keyguard = application.getSystemService(KeyguardManager::class.java)
    application.registerActivityLifecycleCallbacks(this)
  }

  /** The phone has a PIN, a pattern or a password. A fingerprint or a face needs one of them. */
  fun isPossible(): Boolean = keyguard.isDeviceSecure

  /** Whoever took the lock off the phone had to open it for that, so it does not lock them out here. */
  private fun asks(): Boolean = prefs.locks && isPossible()

  fun set(on: Boolean, after: Long, hides: Boolean, activity: Activity?) {
    keep(after, hides)
    prefs.locks = on
    if (!on) state.unlock()
    publish()
    activity?.let(::hide)
  }

  private fun keep(after: Long, hides: Boolean) {
    if (after != prefs.lockAfter) prefs.lockAfter = after
    if (hides != prefs.hides) prefs.hides = hides
  }

  /** At the start of JavaScript. Its settings count, should the two ever differ. */
  fun start(on: Boolean, after: Long, hides: Boolean): Boolean {
    keep(after, hides)
    if (on != prefs.locks) {
      prefs.locks = on
      state.start(asks())
      publish()
    }
    return isLocked
  }

  /** The page of the lock is on the screen. */
  fun shown() {
    state.shown()
    uncover()
  }

  private fun publish() {
    isLocked = state.isLocked
  }

  fun ask(activity: Activity?, title: String, answer: (Boolean) -> Unit) {
    if (!isPossible()) return finish(true, answer)
    if (asking != null || activity !is FragmentActivity) return answer(false)
    if (!activity.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) return answer(false)
    asking = answer
    val callback = object : BiometricPrompt.AuthenticationCallback() {
      override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = answered(true)
      override fun onAuthenticationError(code: Int, text: CharSequence) = answered(false)
    }
    BiometricPrompt(activity, ContextCompat.getMainExecutor(activity), callback).authenticate(
      BiometricPrompt.PromptInfo.Builder()
        .setTitle(title)
        .setAllowedAuthenticators(BIOMETRIC_WEAK or DEVICE_CREDENTIAL)
        .build()
    )
  }

  private fun answered(yes: Boolean) {
    val answer = asking ?: return
    asking = null
    finish(yes, answer)
    if (!yes) comeBack()
  }

  private fun comeBack() {
    if (!state.comeBack(asks(), prefs.lockAfter)) return
    publish()
    PocketopPhoneModule.say("onLock")
  }

  private fun finish(yes: Boolean, answer: (Boolean) -> Unit) {
    if (yes) {
      state.unlock()
      uncover()
      publish()
      PocketopPhoneModule.say("onLock")
    }
    answer(yes)
  }

  // Before the activity starts React, so that the first page that is drawn is the right one.
  override fun onActivityCreated(activity: Activity, saved: Bundle?) {
    if (activity !is ReactActivity) return
    if (!isRecreated) state.start(asks())
    turned = isRecreated
    isRecreated = false
    publish()
    hide(activity)
  }

  override fun onActivityStopped(activity: Activity) {
    if (activity !is ReactActivity) return
    state.leave()
    if (asks() && !state.isShown && !activity.isFinishing && !activity.isChangingConfigurations) cover(activity)
  }

  override fun onActivityStarted(activity: Activity) {
    if (activity !is ReactActivity) return
    // Not on the way back from the question itself, whose answer comes next.
    if (asking == null) comeBack()
    if (!state.isLocked || state.isShown) uncover()
  }

  override fun onActivityDestroyed(activity: Activity) {
    if (activity !is ReactActivity) return
    isRecreated = activity.isChangingConfigurations
    uncover()
    answered(false)
  }

  override fun onActivityResumed(activity: Activity) = Unit
  override fun onActivityPaused(activity: Activity) = Unit
  override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) = Unit

  /** A window of its own, because sheets and questions of the app are windows above its content. */
  private fun cover(activity: Activity) {
    if (cover != null) return
    cover = Dialog(activity, R.style.PocketopCover).apply {
      setCancelable(false)
      setContentView(View(activity))
      window?.setBackgroundDrawable(ColorDrawable(stage(activity)))
      window?.setLayout(MATCH_PARENT, MATCH_PARENT)
      show()
    }
  }

  private fun stage(context: Context): Int = ContextCompat.getColor(context, R.color.pocketop_stage)

  private fun uncover() {
    cover?.dismiss()
    cover = null
  }

  /** Android 12 and older has only one flag for both. */
  val HIDING_FORBIDS_SCREENSHOTS = Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU

  /** No picture in the recent apps. */
  private fun hide(activity: Activity) {
    val hides = prefs.locks && prefs.hides
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      activity.setRecentsScreenshotEnabled(!hides)
    } else {
      activity.window.setFlags(if (hides) FLAG_SECURE else 0, FLAG_SECURE)
    }
  }
}
