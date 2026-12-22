package app.comicbox.reader

import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.lang.ref.WeakReference

class MainActivity : TauriActivity() {
  companion object {
    /** Android can replace the activity while the app runs; Tauri's plugins only ever know the first one. */
    private var latest = WeakReference<MainActivity>(null)
    val current: MainActivity? get() = latest.get()
  }

  private var page: WebView? = null

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    page = webView
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    latest = WeakReference(this)
    // The page closes whatever is open. With nothing left to close, the app steps aside and keeps its place.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        val web = page
        if (web == null) moveTaskToBack(true)
        else web.evaluateJavascript("!!(window.comicBoxBack && window.comicBoxBack())") { if (it != "true") moveTaskToBack(true) }
      }
    })
    // Keeps the app clear of the status bar, the camera cutout and the keyboard.
    val root = findViewById<View>(android.R.id.content)
    root.setBackgroundColor(0xFF121419.toInt())
    ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
      val types = WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      val room: Insets = insets.getInsets(types)
      view.setPadding(room.left, room.top, room.right, room.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }
}
