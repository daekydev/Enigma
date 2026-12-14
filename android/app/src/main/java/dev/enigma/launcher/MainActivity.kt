package dev.enigma.launcher

import android.app.Activity
import android.graphics.Color
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.Spinner
import android.widget.TextView
import android.widget.Toast
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

/**
 * Launcher window: pick a version, press start, and the Rust runtime takes
 * over the surface. All game drawing and touch input lives in native code.
 */
class MainActivity : Activity() {

    private val ui = Handler(Looper.getMainLooper())
    private lateinit var root: FrameLayout
    private lateinit var panel: ScrollView
    private lateinit var statusBar: TextView

    private lateinit var usernameField: EditText
    private lateinit var versionSpinner: Spinner
    private lateinit var loaderSpinner: Spinner
    private lateinit var rendererSpinner: Spinner
    private lateinit var ramSeek: SeekBar
    private lateinit var ramLabel: TextView
    private lateinit var scaleSeek: SeekBar
    private lateinit var scaleLabel: TextView
    private lateinit var progressBar: ProgressBar
    private lateinit var statusText: TextView
    private lateinit var startButton: Button

    private var gameView: GameView? = null
    private var running = false
    private var poll: Runnable? = null
    private val versions = mutableListOf("1.21.4", "1.20.6", "1.20.1", "1.19.4", "1.18.2", "1.16.5", "1.12.2")

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Native.load(this)
        if (!Native.available) {
            showStartupError(Native.loadError ?: "bilinmeyen hata")
            return
        }
        Native.nativeInit(filesDir.absolutePath, applicationInfo.nativeLibraryDir)
        root = FrameLayout(this)
        root.setBackgroundColor(Color.parseColor("#101014"))
        panel = buildPanel()
        root.addView(panel, matchParent())
        statusBar = TextView(this).apply {
            setTextColor(Color.WHITE)
            textSize = 13f
            setBackgroundColor(Color.parseColor("#AA000000"))
            setPadding(24, 12, 24, 12)
            visibility = View.GONE
        }
        root.addView(statusBar, FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.TOP or Gravity.CENTER_HORIZONTAL
        ).apply { topMargin = 24 })
        setContentView(root)
        loadSettings()
        fetchVersions()
        reportLastCrash()
    }

    // ---------------------------------------------------------------- errors

    /** Shows why the native library could not be loaded. */
    private fun showStartupError(message: String) {
        val view = TextView(this).apply {
            text = "Uygulama baslatilamadi.\n\n$message"
            setTextColor(Color.WHITE)
            setTextIsSelectable(true)
            textSize = 13f
            setPadding(48, 48, 48, 48)
            setBackgroundColor(Color.parseColor("#101014"))
        }
        setContentView(ScrollView(this).apply { addView(view) })
    }

    /** Shows the crash text of the previous run, then deletes it. */
    private fun reportLastCrash() {
        val file = File(filesDir, "crash.txt")
        if (!file.isFile) return
        val text = runCatching { file.readText() }.getOrNull() ?: return
        file.delete()
        android.app.AlertDialog.Builder(this)
            .setTitle("Onceki acilis kapandi")
            .setMessage(text.take(3000))
            .setPositiveButton("Tamam", null)
            .show()
    }

    // ------------------------------------------------------------------- UI

    private fun matchParent() = FrameLayout.LayoutParams(
        ViewGroup.LayoutParams.MATCH_PARENT,
        ViewGroup.LayoutParams.MATCH_PARENT
    )

    private fun text(value: String, size: Float = 14f, color: Int = Color.parseColor("#E8F5EC")): TextView =
        TextView(this).apply {
            text = value
            textSize = size
            setTextColor(color)
            setPadding(0, 12, 0, 6)
        }

    private fun buildPanel(): ScrollView {
        val scroll = ScrollView(this)
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(48, 48, 48, 64)
            setBackgroundColor(Color.parseColor("#101014"))
        }

        column.addView(text("ENIGMA", 30f, Color.parseColor("#4EC97E")))
        column.addView(text("Minecraft Java on Android, native Rust runtime", 13f, Color.parseColor("#8A9A8F")))

        column.addView(text("Kullanici adi"))
        usernameField = EditText(this).apply {
            setText("Player")
            inputType = InputType.TYPE_CLASS_TEXT
            setTextColor(Color.WHITE)
        }
        column.addView(usernameField)

        column.addView(text("Surum"))
        versionSpinner = Spinner(this).apply {
            adapter = ArrayAdapter(this@MainActivity, android.R.layout.simple_spinner_item, versions)
                .apply { setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item) }
        }
        column.addView(versionSpinner)

        column.addView(text("Mod yukleyici"))
        loaderSpinner = Spinner(this).apply {
            adapter = ArrayAdapter(
                this@MainActivity,
                android.R.layout.simple_spinner_item,
                listOf("vanilla", "fabric", "quilt")
            ).apply { setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item) }
        }
        column.addView(loaderSpinner)

        column.addView(text("Isleyici (renderer)"))
        rendererSpinner = Spinner(this).apply {
            adapter = ArrayAdapter(
                this@MainActivity,
                android.R.layout.simple_spinner_item,
                listOf("gles", "gl4es")
            ).apply { setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item) }
        }
        column.addView(rendererSpinner)

        ramLabel = text("RAM: 2048 MB")
        column.addView(ramLabel)
        ramSeek = SeekBar(this).apply {
            max = 70
            progress = 15
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(bar: SeekBar?, value: Int, fromUser: Boolean) {
                    ramLabel.text = "RAM: ${(value + 5) * 128} MB"
                }
                override fun onStartTrackingTouch(bar: SeekBar?) {}
                override fun onStopTrackingTouch(bar: SeekBar?) {}
            })
        }
        column.addView(ramSeek)

        scaleLabel = text("Kontrol boyutu: 1.00x")
        column.addView(scaleLabel)
        scaleSeek = SeekBar(this).apply {
            max = 14
            progress = 4
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(bar: SeekBar?, value: Int, fromUser: Boolean) {
                    scaleLabel.text = "Kontrol boyutu: ${"%.2f".format(0.6f + value * 0.1f)}x"
                }
                override fun onStartTrackingTouch(bar: SeekBar?) {}
                override fun onStopTrackingTouch(bar: SeekBar?) {}
            })
        }
        column.addView(scaleSeek)

        startButton = Button(this).apply {
            text = "BASLAT"
            setTextColor(Color.parseColor("#101014"))
            setBackgroundColor(Color.parseColor("#4EC97E"))
            setOnClickListener { start() }
        }
        column.addView(startButton, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = 32 })

        progressBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 1000
            visibility = View.GONE
        }
        column.addView(progressBar)

        statusText = text("", 13f, Color.parseColor("#8A9A8F"))
        column.addView(statusText)

        column.addView(text(
            "Java calisma zamani (jre) ve LWJGL kutuphanesi APK icinde gelmezse " +
                "uygulama bunlari ister. Surum dosyalari ilk baslatmada indirilir.",
            12f,
            Color.parseColor("#5F6F64")
        ))

        scroll.addView(column)
        return scroll
    }

    // -------------------------------------------------------------- actions

    private fun loadSettings() {
        val prefs = getSharedPreferences("enigma", MODE_PRIVATE)
        usernameField.setText(prefs.getString("username", "Player"))
        ramSeek.progress = prefs.getInt("ram", 15)
        scaleSeek.progress = prefs.getInt("scale", 4)
        ramLabel.text = "RAM: ${(ramSeek.progress + 5) * 128} MB"
        scaleLabel.text = "Kontrol boyutu: ${"%.2f".format(0.6f + scaleSeek.progress * 0.1f)}x"
    }

    private fun saveSettings() {
        getSharedPreferences("enigma", MODE_PRIVATE).edit()
            .putString("username", usernameField.text.toString().ifBlank { "Player" })
            .putInt("ram", ramSeek.progress)
            .putInt("scale", scaleSeek.progress)
            .apply()
    }

    private fun configJson(): String {
        val config = JSONObject()
        config.put("username", usernameField.text.toString().ifBlank { "Player" })
        config.put("version", versionSpinner.selectedItem?.toString() ?: "1.21.4")
        config.put("loader", loaderSpinner.selectedItem?.toString() ?: "vanilla")
        config.put("ram_mb", (ramSeek.progress + 5) * 128)
        config.put("width", 1280)
        config.put("height", 720)
        config.put("vsync", 0)
        config.put("renderer", rendererSpinner.selectedItem?.toString() ?: "gles")
        config.put("game_dir", File(filesDir, "game").absolutePath)
        config.put("control_scale", 0.6f + scaleSeek.progress * 0.1f)
        config.put("control_opacity", 0.55f)
        config.put("sensitivity", 1.0f)
        config.put("debug", false)
        return config.toString()
    }

    private fun start() {
        if (running) return
        saveSettings()
        Native.nativeSetControls(0.6f + scaleSeek.progress * 0.1f, 0.55f)
        showGame()
        val config = configJson()
        val jreHome = File(filesDir, "jre").absolutePath
        thread(name = "enigma-prepare") {
            if (Assets.hasBundledRuntime(this) && !Assets.runtimeInstalled(this)) {
                ui.post { statusBar.text = "Java calisma zamani kuruluyor..." }
                Assets.install(this, "jre", File(filesDir, "jre"))
            }
            if (Assets.hasBundledNatives(this)) {
                Assets.install(this, "natives", File(filesDir, "natives"))
            }
            val started = Native.nativeStartGame(config, jreHome)
            if (!started) {
                ui.post {
                    showPanel()
                    Toast.makeText(this, "Oyun baslatilamadi, log'a bak", Toast.LENGTH_LONG).show()
                }
            }
        }
        startPolling()
    }

    private fun showGame() {
        if (!Native.available) return
        running = true
        panel.visibility = View.GONE
        if (gameView == null) {
            gameView = GameView(this).apply { requestFocus() }
            root.addView(gameView, 0, matchParent())
        }
        gameView?.visibility = View.VISIBLE
        statusBar.visibility = View.VISIBLE
        statusBar.text = "Baslatiliyor..."
        progressBar.visibility = View.VISIBLE
    }

    private fun showPanel() {
        running = false
        panel.visibility = View.VISIBLE
        gameView?.visibility = View.GONE
        statusBar.visibility = View.GONE
        progressBar.visibility = View.GONE
    }

    private fun startPolling() {
        poll?.let { ui.removeCallbacks(it) }
        val runnable = object : Runnable {
            override fun run() {
                val json = runCatching { JSONObject(Native.nativeStatus()) }.getOrNull()
                if (json != null) {
                    val message = json.optString("message")
                    val progress = json.optDouble("progress", 0.0)
                    val active = json.optBoolean("running")
                    statusBar.text = message
                    progressBar.progress = (progress * 1000).toInt()
                    statusText.text = message
                    if (progress >= 0.99 || (!active && message.startsWith("Oyun kapandi"))) {
                        statusBar.visibility = View.GONE
                        progressBar.visibility = View.GONE
                    }
                    if (!active && message.startsWith("Hata")) {
                        showPanel()
                        Toast.makeText(this@MainActivity, message, Toast.LENGTH_LONG).show()
                        return
                    }
                }
                ui.postDelayed(this, 400)
            }
        }
        poll = runnable
        ui.post(runnable)
    }

    private fun fetchVersions() {
        thread(name = "enigma-versions") {
            val list = mutableListOf<String>()
            runCatching {
                val url = URL("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
                val connection = url.openConnection() as HttpURLConnection
                connection.connectTimeout = 15000
                connection.readTimeout = 15000
                val body = connection.inputStream.bufferedReader().use { it.readText() }
                val array = JSONObject(body).getJSONArray("versions")
                for (i in 0 until array.length()) {
                    val item = array.getJSONObject(i)
                    if (item.optString("type") == "release") list.add(item.getString("id"))
                }
            }
            if (list.isNotEmpty()) {
                ui.post {
                    versions.clear()
                    versions.addAll(list)
                    (versionSpinner.adapter as ArrayAdapter<*>).notifyDataSetChanged()
                    versionSpinner.setSelection(0)
                }
            }
        }
    }

    // ---------------------------------------------------------------- input

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (!running) return super.onKeyDown(keyCode, event)
        val glfw = Keys.toGlfw(keyCode)
        if (glfw > 0) {
            Native.nativeKey(glfw, true)
            return true
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        if (!running) return super.onKeyUp(keyCode, event)
        val glfw = Keys.toGlfw(keyCode)
        if (glfw > 0) {
            Native.nativeKey(glfw, false)
            return true
        }
        return super.onKeyUp(keyCode, event)
    }

    override fun onBackPressed() {
        if (running) {
            Native.nativeKey(256, true)
            Native.nativeKey(256, false)
            return
        }
        super.onBackPressed()
    }

    override fun onPause() {
        super.onPause()
    }

    override fun onDestroy() {
        poll?.let { ui.removeCallbacks(it) }
        super.onDestroy()
    }
}
