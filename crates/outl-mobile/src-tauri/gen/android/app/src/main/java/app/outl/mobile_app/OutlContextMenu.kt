package app.outl.mobile_app

import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.widget.FrameLayout
import android.widget.PopupMenu
import org.json.JSONObject
import java.lang.ref.WeakReference

/**
 * Presents the long-press menu as the system's popup menu, at the finger.
 *
 * **Who owns what:** the page owns the rows (`src/lib/native-menu.ts`).
 * It calls `window.OutlContextMenu.post(json)` with
 * `{ token, entries: [{ id, label, destructive, section, symbol }], anchor }`, and this
 * object only draws them and answers with
 * `window.__outlApplyContextMenu({ token, id })`, `id` being `null` when
 * the menu is dismissed. No label, id or action is known here.
 *
 * **Sections** (`@outl/shared/context-actions`) arrive already in order,
 * destructive last; each becomes a group of its own, behind the divider
 * Android 9+ draws. `symbol` is an SF Symbol name and is not drawn here.
 *
 * **The anchor** is a transparent view placed over the rect the page sent
 * (the block's bullet, or the finger on a page row), in document CSS px:
 * times the display density, minus the WebView's own scroll, it is a
 * pixel inside the WebView, offset by where the WebView sits in the
 * activity's content frame. It is removed when the menu goes away.
 *
 * **Load order:** [attach] exposes the interface before the first
 * `loadUrl`, like [OutlSafeArea]. Until then the page sees no
 * `window.OutlContextMenu` and draws its own HTML sheet.
 */
object OutlContextMenu {
  private var web: WeakReference<WebView>? = null
  private val bridge = Bridge()

  /** Called by the page on the JavaBridge thread; everything else runs on the UI thread. */
  class Bridge {
    @JavascriptInterface
    fun post(json: String) {
      val target = web?.get() ?: return
      target.post { present(target, json) }
    }
  }

  fun attach(webView: WebView) {
    if (web?.get() === webView) return
    webView.addJavascriptInterface(bridge, "OutlContextMenu")
    web = WeakReference(webView)
  }

  private fun present(webView: WebView, json: String) {
    val request = try {
      JSONObject(json)
    } catch (e: org.json.JSONException) {
      return
    }
    val token = request.optInt("token", -1)
    val entries = request.optJSONArray("entries") ?: return
    val host = webView.rootView.findViewById<ViewGroup>(android.R.id.content)
    if (token < 0 || entries.length() == 0 || host == null) {
      reply(webView, token, null)
      return
    }

    val anchor = anchorView(webView, host, request.optJSONObject("anchor"))
    val popup = PopupMenu(webView.context, anchor, Gravity.NO_GRAVITY)
    val ids = ArrayList<String>(entries.length())
    var group = -1
    var section: String? = null
    for (i in 0 until entries.length()) {
      val e = entries.optJSONObject(i) ?: continue
      val next = e.optString("section")
      if (group < 0 || next != section) {
        group++
        section = next
      }
      // The item id is the index into `ids`, so any string id round-trips.
      popup.menu.add(group, ids.size, ids.size, e.optString("label"))
      ids.add(e.optString("id"))
    }
    if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P) {
      popup.menu.setGroupDividerEnabled(true)
    }

    var answered = false
    popup.setOnMenuItemClickListener { item ->
      answered = true
      reply(webView, token, ids.getOrNull(item.itemId))
      true
    }
    // Fires after a click too, hence the flag.
    popup.setOnDismissListener {
      host.removeView(anchor)
      if (!answered) reply(webView, token, null)
    }
    popup.show()
  }

  /** A transparent view over the anchor rect, inside the content frame. */
  private fun anchorView(webView: WebView, host: ViewGroup, anchor: JSONObject?): View {
    val d = webView.resources.displayMetrics.density
    val x = anchor?.optDouble("x", Double.NaN) ?: Double.NaN
    val y = anchor?.optDouble("y", Double.NaN) ?: Double.NaN
    val w = anchor?.optDouble("width", 1.0) ?: 1.0
    val h = anchor?.optDouble("height", 1.0) ?: 1.0
    val left = if (x.isNaN()) webView.width / 2f else (x * d).toFloat() - webView.scrollX
    val top = if (y.isNaN()) webView.height / 2f else (y * d).toFloat() - webView.scrollY
    val view = View(webView.context)
    val params = FrameLayout.LayoutParams(
      maxOf((w * d).toInt(), 1),
      maxOf((h * d).toInt(), 1),
    )
    val webAt = IntArray(2).also { webView.getLocationInWindow(it) }
    val hostAt = IntArray(2).also { host.getLocationInWindow(it) }
    view.x = (webAt[0] - hostAt[0]) + left
    view.y = (webAt[1] - hostAt[1]) + top
    host.addView(view, params)
    return view
  }

  private fun reply(webView: WebView, token: Int, id: String?) {
    val payload = JSONObject()
      .put("token", token)
      .put("id", id ?: JSONObject.NULL)
    webView.evaluateJavascript(
      "window.__outlApplyContextMenu&&window.__outlApplyContextMenu($payload);",
      null,
    )
  }
}
