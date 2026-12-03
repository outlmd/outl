package app.outl.mobile_app

import android.content.res.Resources
import android.util.TypedValue
import android.webkit.JavascriptInterface
import android.webkit.WebView
import java.lang.ref.WeakReference

/**
 * Publishes the system font scale (Settings → Display → Font size) to the
 * web layer.
 *
 * **Why this exists:** the page sizes every type token as
 * `calc(Npx * var(--outl-type-scale))` (`src/lib/text-scale.ts`), and this
 * is where the ratio comes from. We report what `applyDimension(SP, 17)`
 * gives over its DIP equivalent, so Android 14's non-linear curve (large
 * text grows less than small text) is already in the number, measured at
 * the body size the page scales from.
 *
 * **What must not happen at the same time:** the WebView's own
 * `textZoom` follows the font scale by default, so with both in place the
 * page would be scaled twice. `MainActivity` pins `textZoom = 100` in the
 * same change that wires this object, and lists `fontScale` in the
 * manifest's `configChanges`, so a font-size change reaches
 * [onConfigurationChanged] instead of recreating the activity and
 * reloading the page.
 *
 * **Load order:** the same two directions as [OutlSafeArea]. [attach]
 * exposes `window.OutlTextScale` before the first `loadUrl`, so the first
 * document reads the value synchronously at boot, and every change is
 * pushed to the document that exists now.
 */
object OutlTextScale {
  /** The body size the page's ratio is measured at, in sp. */
  private const val BODY_SP = 17f

  @Volatile private var latest: String = json(1f)
  private var web: WeakReference<WebView>? = null
  private val bridge = Bridge()

  /** Read by the page on its own thread, hence [latest] is volatile. */
  class Bridge {
    @JavascriptInterface fun get(): String = latest
  }

  /**
   * Exposes `window.OutlTextScale` on [webView] before it navigates
   * anywhere, and records the scale it will report.
   */
  fun attach(webView: WebView) {
    latest = json(scaleOf(webView.resources))
    if (web?.get() === webView) return
    webView.addJavascriptInterface(bridge, "OutlTextScale")
    web = WeakReference(webView)
  }

  /** Called from `MainActivity.onConfigurationChanged`. */
  fun onConfigurationChanged(resources: Resources) {
    val next = json(scaleOf(resources))
    if (next == latest) return
    latest = next
    val target = web?.get()?.takeIf { it.isAttachedToWindow } ?: return
    target.evaluateJavascript(
      "window.__outlTextScale=$latest;" +
        "window.__outlApplyTextScale&&window.__outlApplyTextScale(window.__outlTextScale);",
      null,
    )
  }

  /**
   * The activity's [Resources] are already updated when
   * `onConfigurationChanged` runs, and on Android 14+ their display
   * metrics carry the non-linear font-scale converter, so
   * `applyDimension(SP)` gives the size the system really draws.
   */
  private fun scaleOf(resources: Resources): Float {
    val metrics = resources.displayMetrics
    val sp = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, BODY_SP, metrics)
    val dp = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, BODY_SP, metrics)
    return if (dp > 0f) sp / dp else 1f
  }

  private fun json(scale: Float): String =
    String.format(java.util.Locale.ROOT, """{"scale":%.4f}""", scale)
}
