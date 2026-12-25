package app.pocketop.phone.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.text.TextPaint
import android.text.TextUtils
import android.util.TypedValue
import androidx.core.content.res.ResourcesCompat
import androidx.core.graphics.PathParser
import app.pocketop.phone.R
import app.pocketop.phone.widgets.WidgetData.Mark
import app.pocketop.phone.widgets.WidgetData.Point
import kotlin.math.ceil
import kotlin.math.min

/**
 * The pixels of one piece. Each is a mask of one colour, which Drawing.kt tints: one byte for a
 * pixel, and the same picture for the light and the dark theme.
 *
 * All text is drawn here, because Android gives RemoteViews no font of an app: the launcher reads
 * them with a restricted context, in which TextView leaves font resources out.
 */
internal class Pictures(private val context: Context) : Type {
  private val metrics = context.resources.displayMetrics
  private val density = metrics.density
  private val made = HashMap<Any, Bitmap>()
  private val faces = HashMap<Int, Typeface>()

  /** The fonts that the app has for its screens, from app.json. */
  @SuppressLint("DiscouragedApi")
  private fun face(weight: Int) = faces.getOrPut(weight) {
    val name = if (weight >= 600) "geist_semi_bold" else if (weight >= 500) "geist_medium" else "geist_regular"
    val id = context.resources.getIdentifier(name, "font", context.packageName)
    (if (id == 0) null else ResourcesCompat.getFont(context, id))
      ?: Typeface.create(if (weight >= 500) "sans-serif-medium" else "sans-serif", Typeface.NORMAL)
  }

  private fun letters(style: Style, scale: Float) = TextPaint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
    typeface = face(style.weight)
    // TextPaint has a density of its own, which is 1.
    textSize = style.size * scale * this@Pictures.density
    letterSpacing = style.spacing / 100
    if (style.hasEqualDigits) fontFeatureSettings = "'tnum'"
    color = Color.WHITE
  }

  override fun scale(style: Style): Float {
    // Android 14 enlarges large sizes less than small ones, which this follows.
    val pixels = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, style.size, metrics)
    return min(pixels / (style.size * density), style.most)
  }

  /** With one spacing more, so that the last letter is not cut where the letters stand closer. */
  override fun width(text: String, style: Style, scale: Float): Float =
    letters(style, scale).measureText(text) / density - min(0f, style.spacing / 100 * style.size * scale)

  private fun pixels(dp: Float) = ceil(dp * density).toInt().coerceAtLeast(1)

  private fun paint(stroke: Float? = null) = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    color = Color.WHITE
    if (stroke == null) return@apply
    style = Paint.Style.STROKE
    strokeWidth = stroke * density
    strokeCap = Paint.Cap.ROUND
    strokeJoin = Paint.Join.ROUND
  }

  /** `corner` is that of the widget, for a curve that reaches to its lower edge. */
  fun of(box: Box, draws: Draws, corner: Float = 0f): Bitmap = made.getOrPut(listOf(box.w, box.h, draws, corner)) {
    val isTap = draws is Draws.Tap
    val bitmap = Bitmap.createBitmap(
      if (isTap) 1 else pixels(box.w),
      if (isTap) 1 else pixels(box.h),
      Bitmap.Config.ALPHA_8,
    )
    bitmap.density = metrics.densityDpi
    val canvas = Canvas(bitmap)
    when (draws) {
      is Draws.Words -> words(canvas, box, draws)
      is Draws.Sign -> sign(canvas, bitmap, draws.glyph)
      is Draws.Logo -> logo(canvas, bitmap, draws.mark)
      is Draws.Shapes -> shapes(canvas, box, draws)
      is Draws.Arc -> arc(canvas, box, draws)
      is Draws.Curve -> {
        cut(canvas, box, corner)
        curve(canvas, box, draws)
      }
      is Draws.Area -> {
        cut(canvas, box, corner)
        for (part in draws.parts) if (part.size > 1) canvas.drawPath(below(pathOf(part), part, box), paint())
      }
      is Draws.Tap -> {}
    }
    bitmap
  }

  private fun words(canvas: Canvas, box: Box, words: Draws.Words) {
    val paint = letters(words.style, words.scale)
    val text = TextUtils.ellipsize(words.text, paint, box.w * density + 1, TextUtils.TruncateAt.END)
    canvas.drawText(text, 0, text.length, 0f, words.style.baseline(words.scale) * density, paint)
  }

  private fun sign(canvas: Canvas, bitmap: Bitmap, glyph: Glyph) {
    val id = when (glyph) {
      Glyph.WARNING -> R.drawable.pocketop_warning
      Glyph.CRITICAL -> R.drawable.pocketop_critical
      Glyph.FINE -> R.drawable.pocketop_fine
      Glyph.AWAY -> R.drawable.pocketop_away
      Glyph.BATTERY -> R.drawable.pocketop_battery
      Glyph.CHARGING -> R.drawable.pocketop_charging
      Glyph.ASLEEP -> R.drawable.pocketop_asleep
      Glyph.STOPPED -> R.drawable.pocketop_stopped
      Glyph.AGAIN -> R.drawable.pocketop_again
      Glyph.LOGO -> R.drawable.pocketop_sign
    }
    val drawable = context.getDrawable(id) ?: return
    drawable.setBounds(0, 0, bitmap.width, bitmap.height)
    drawable.draw(canvas)
  }

  /** The path comes from src/lib/marks.ts. One that Android cannot read shows nothing. */
  @SuppressLint("RestrictedApi")
  private fun logo(canvas: Canvas, bitmap: Bitmap, mark: Mark) {
    val path: Path? = try {
      PathParser.createPathFromPathData(mark.path)
    } catch (_: RuntimeException) {
      null
    }
    if (path == null) return
    canvas.scale(bitmap.width / 24f, bitmap.height / 24f)
    // The lines of a sign are 2 wide on its grid.
    canvas.drawPath(path, if (mark.isFilled) paint() else paint(2 / density))
  }

  private fun rounded(box: Box) = RectF(box.x * density, box.y * density, box.right * density, box.bottom * density)

  private fun shapes(canvas: Canvas, box: Box, draws: Draws.Shapes) {
    val outer = Path()
    outer.addRoundRect(rounded(Box(0f, 0f, box.w, box.h)), draws.outer * density, draws.outer * density, Path.Direction.CW)
    canvas.clipPath(outer)
    for (shape in draws.shapes) canvas.drawRoundRect(rounded(shape), draws.radius * density, draws.radius * density, paint())
  }

  private fun arc(canvas: Canvas, box: Box, arc: Draws.Arc) {
    val half = arc.stroke * density / 2
    val area = RectF(half, half, box.w * density - half, box.h * density - half)
    if (arc.degrees >= 360) canvas.drawOval(area, paint(arc.stroke)) else canvas.drawArc(area, -90f, arc.degrees, false, paint(arc.stroke))
  }

  /** Android before 12 does not cut what reaches over the round corners. */
  private fun cut(canvas: Canvas, box: Box, corner: Float) {
    if (corner <= 0) return
    val round = corner * density
    // The upper corners lie outside, also when the box is lower than one corner is high.
    val shape = RectF(0f, -2 * round, pixels(box.w).toFloat(), pixels(box.h).toFloat())
    canvas.clipPath(Path().apply { addRoundRect(shape, round, round, Path.Direction.CW) })
  }

  private fun pathOf(part: List<Dot>) = Path().apply {
    part.forEachIndexed { index, dot ->
      if (index == 0) moveTo(dot.x * density, dot.y * density) else lineTo(dot.x * density, dot.y * density)
    }
  }

  /** The area between the line through these dots and the foot of the box, to its last whole pixel. */
  private fun below(line: Path, part: List<Dot>, box: Box) = Path(line).apply {
    lineTo(part.last().x * density, pixels(box.h).toFloat())
    lineTo(part.first().x * density, pixels(box.h).toFloat())
    close()
  }

  private fun curve(canvas: Canvas, box: Box, curve: Draws.Curve) {
    val height = box.h * density
    val top = curve.parts.flatten().minOfOrNull { it.y * density } ?: return
    val area = paint().apply {
      shader = LinearGradient(
        0f, top, 0f, height,
        Color.argb((curve.fade * 255).toInt(), 255, 255, 255), Color.TRANSPARENT,
        Shader.TileMode.CLAMP,
      )
    }
    val line = paint(curve.stroke)
    for (part in curve.parts) {
      val path = pathOf(part)
      // A single point is a dot, which a line to itself draws.
      if (part.size == 1) path.lineTo(part[0].x * density, part[0].y * density)
      if (curve.fade > 0 && part.size > 1) canvas.drawPath(below(path, part, box), area)
      canvas.drawPath(path, line)
    }
  }

  companion object {
    const val DAY_MS = 86_400_000L

    /** More than two and a half quarters of an hour without a point: the machine was off or asleep. */
    const val GAP_MS = 2_250_000L

    /** The pieces of a curve without a gap. */
    fun parts(curve: List<Point>): List<List<Point>> {
      val parts = mutableListOf<MutableList<Point>>()
      for (point in curve) {
        val last = parts.lastOrNull()
        if (last == null || point.time - last.last().time > GAP_MS) parts += mutableListOf(point) else last += point
      }
      return parts
    }
  }
}
