package app.comicbox.reader

import android.app.Activity
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Environment
import android.os.storage.StorageManager
import android.provider.OpenableColumns
import android.provider.Settings
import android.view.View
import android.webkit.WebView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import kotlin.concurrent.thread

@InvokeArg
class BarsArgs {
  var color: String = "#121419"
  var light: Boolean = false
  var hidden: Boolean = false
}

@TauriPlugin
class PhonePlugin(private val first: Activity) : Plugin(first) {
  private val activity: Activity get() = MainActivity.current ?: first
  private val waiting = mutableListOf<Uri>()

  override fun load(webView: WebView) = remember(activity.intent)

  override fun onNewIntent(intent: Intent) = remember(intent)

  private fun remember(intent: Intent?) {
    val fromHistory = (intent?.flags ?: 0) and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
    val uri = intent?.data
    if (intent?.action == Intent.ACTION_VIEW && uri != null && !fromHistory) synchronized(waiting) { waiting.add(uri) }
  }

  private fun answer(invoke: Invoke, value: Any) = invoke.resolve(JSObject().apply { put("value", value) })

  @Command
  fun access(invoke: Invoke) = answer(invoke, Environment.isExternalStorageManager())

  @Command
  fun ask(invoke: Invoke) {
    try {
      activity.startActivity(Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:${activity.packageName}")))
    } catch (e: Exception) {
      activity.startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
    }
    invoke.resolve()
  }

  @Command
  fun roots(invoke: Invoke) {
    val list = JSArray()
    for (volume in activity.getSystemService(StorageManager::class.java).storageVolumes) {
      val folder = volume.directory ?: continue
      val name = if (volume.isPrimary) "This device" else volume.getDescription(activity)
      list.put(JSArray().apply { put(name); put(folder.absolutePath) })
    }
    answer(invoke, list)
  }

  /** Other apps hand over a stream, not a file, so the comic is copied into the app first. */
  @Command
  fun opened(invoke: Invoke) {
    val uris = synchronized(waiting) { waiting.toList().also { waiting.clear() } }
    thread {
      val list = JSArray()
      try {
        for (uri in uris) list.put(copy(uri))
        answer(invoke, list)
      } catch (e: Exception) {
        invoke.reject("That comic could not be opened.")
      }
    }
  }

  private fun copy(uri: Uri): String {
    val folder = File(activity.dataDir, "opened").apply { mkdirs() }
    val shown = activity.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
      ?.use { if (it.moveToFirst()) it.getString(0) else null }
    val name = File(shown ?: uri.lastPathSegment ?: "Comic.cbz").name
    val target = File(folder, name)
    val part = File(folder, "$name.part")
    activity.contentResolver.openInputStream(uri)!!.use { from -> part.outputStream().use { from.copyTo(it) } }
    // Opening the same comic again keeps the first copy, and with it your place.
    if (target.length() == part.length()) part.delete() else part.renameTo(target)
    return target.absolutePath
  }

  @Command
  fun bars(invoke: Invoke) {
    val args = invoke.parseArgs(BarsArgs::class.java)
    activity.runOnUiThread {
      activity.findViewById<View>(android.R.id.content).setBackgroundColor(Color.parseColor(args.color))
      val bars = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
      bars.isAppearanceLightStatusBars = args.light
      bars.isAppearanceLightNavigationBars = args.light
      bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
      if (args.hidden) bars.hide(WindowInsetsCompat.Type.systemBars()) else bars.show(WindowInsetsCompat.Type.systemBars())
      invoke.resolve()
    }
  }
}
