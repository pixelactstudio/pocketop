package app.pocketop.phone.widgets

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.Intent
import android.os.Bundle
import app.pocketop.phone.Links

/**
 * What Android opens to set a widget up. It waits for a result, which the activity of the app cannot
 * give, because that one lives in its own task. So this one stays behind, invisible, and opens the
 * page /widget of the app. When the app goes, it sees whether a machine was chosen, and says so.
 */
class WidgetSetupActivity : Activity() {
  private var id = AppWidgetManager.INVALID_APPWIDGET_ID
  private var hasLeft = false

  override fun onCreate(saved: Bundle?) {
    super.onCreate(saved)
    id = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
    setResult(RESULT_CANCELED, result())
    if (Widgets.kindOf(this, id) == null) return finish()
    hasLeft = saved != null
    if (!hasLeft) startActivity(Links.intent(this, "${Looks.SETUP}$id"))
  }

  override fun onStop() {
    super.onStop()
    hasLeft = true
  }

  override fun onResume() {
    super.onResume()
    if (!hasLeft || isFinishing) return
    if (WidgetSettings(this)[id] != null) setResult(RESULT_OK, result())
    finish()
  }

  private fun result() = Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
}
