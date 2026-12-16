package dev.enigma.launcher

import android.Manifest
import android.app.Activity
import android.app.ActivityManager
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.text.InputType
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.Spinner
import android.widget.TextView
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

/**
 * Launcher window: pick a version, set game options, manage mods, install a Java
 * runtime, press start, and the Rust runtime takes over the surface. All game
 * drawing and touch input lives in native code.
 */
class MainActivity : Activity() {

    private companion object {
        const val REQ_MOD = 1001
        const val REQ_JRE = 1002
        const val REQ_NOTIFY = 1003
        val LOADERS = listOf("vanilla", "fabric", "quilt")
        val RESOLUTIONS = listOf("854x480", "1280x720", "1600x900", "1920x1080", "2400x1080")
        val GRAPHICS = listOf("Değiştirme", "Hızlı (fast)", "Güzel (fancy)", "Fantezi (fabulous)")
        val SCALES = listOf(40, 50, 60, 70, 80, 90, 100)
        val FPS = listOf(30, 60, 90, 120, 144, 260)
    }

    private val ui = Handler(Looper.getMainLooper())
    private lateinit var root: FrameLayout
    private lateinit var panel: ScrollView
    private lateinit var statusBar: TextView

    private lateinit var usernameField: EditText
    private lateinit var versionSpinner: Spinner
    private lateinit var loaderSpinner: Spinner
    private lateinit var loaderVersionSpinner: Spinner
    private lateinit var loaderNote: TextView
    private lateinit var downloadButton: Button
    private lateinit var rendererSpinner: Spinner
    private lateinit var graphicsSpinner: Spinner
    private lateinit var resolutionSpinner: Spinner
    private lateinit var ramSeek: SeekBar
    private lateinit var ramLabel: TextView
    private lateinit var scaleSeek: SeekBar
    private lateinit var scaleLabel: TextView
    private lateinit var chunkSeek: SeekBar
    private lateinit var chunkLabel: TextView
    private lateinit var simSeek: SeekBar
    private lateinit var simLabel: TextView
    private lateinit var fpsSeek: SeekBar
    private lateinit var fpsLabel: TextView
    private lateinit var renderSeek: SeekBar
    private lateinit var renderLabel: TextView
    private lateinit var optimizeBox: CheckBox
    private lateinit var forceOptionsBox: CheckBox
    private lateinit var modsButton: Button
    private lateinit var javaButton: Button
    private lateinit var progressBar: ProgressBar
    private lateinit var statusText: TextView
    private lateinit var startButton: Button

    private var gameView: GameView? = null
    private var running = false
    private var pendingStart = false
    private var poll: Runnable? = null
    private var deviceRamMb = 0
    private var loadersFetching = false
    private var savedLoaderVersion: String? = null
    private val loaderVersions = mutableListOf("en son (otomatik)")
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
        askNotificationPermission()
        reportLastCrash()
    }

    // ---------------------------------------------------------------- errors

    /** Shows why the native library could not be loaded. */
    private fun showStartupError(message: String) {
        val view = TextView(this).apply {
            text = "Uygulama başlatılamadı.\n\n$message"
            setTextColor(Color.WHITE)
            setTextIsSelectable(true)
            textSize = 13f
            setPadding(48, 48, 48, 48)
            setBackgroundColor(Color.parseColor("#101014"))
        }
        setContentView(ScrollView(this).apply { addView(view) })
    }

    /** Shows the crash text of the previous run, keeping the file for the log button. */
    private fun reportLastCrash() {
        val file = File(filesDir, "crash.txt")
        if (!file.isFile) return
        val text = runCatching { file.readText() }.getOrNull() ?: return
        // Keep a copy that the "Hata günlüğü (tam)" button can still read.
        runCatching { File(filesDir, "crash.last.txt").writeText(text) }
        file.delete()
        AlertDialog.Builder(this)
            .setTitle("Önceki açılış kapandı")
            .setMessage(text.take(3000))
            .setPositiveButton("Tamam", null)
            .show()
    }

    /** Shows the full error logs so the user can read or copy them. */
    private fun showLogDialog() {
        val builder = StringBuilder()
        val crash = File(filesDir, "crash.txt")
        val crashLast = File(filesDir, "crash.last.txt")
        val crashFile = when {
            crash.isFile -> crash
            crashLast.isFile -> crashLast
            else -> null
        }
        if (crashFile != null) {
            builder.append("===== crash.txt =====\n")
            builder.append(runCatching { crashFile.readText() }.getOrDefault("(okunamadı)"))
            builder.append("\n\n")
        }
        val stdout = File(filesDir, "game/logs/stdout.log")
        if (stdout.isFile) {
            builder.append("===== stdout.log =====\n")
            builder.append(runCatching { stdout.readText() }.getOrDefault("(okunamadı)"))
            builder.append("\n\n")
        }
        val latest = File(filesDir, "game/logs/latest.log")
        if (latest.isFile) {
            builder.append("===== latest.log =====\n")
            builder.append(runCatching { latest.readText() }.getOrDefault("(okunamadı)"))
        }
        if (builder.isEmpty()) builder.append("Henüz günlük yok.")
        val text = builder.toString()
        val scroll = ScrollView(this)
        val view = TextView(this).apply {
            setText(text)
            setTextIsSelectable(true)
            textSize = 11f
            setTextColor(Color.parseColor("#E8F5EC"))
            setPadding(24, 24, 24, 24)
        }
        scroll.addView(view)
        AlertDialog.Builder(this)
            .setTitle("Hata günlüğü")
            .setView(scroll)
            .setPositiveButton("Kopyala") { _, _ ->
                val clipboard = getSystemService(CLIPBOARD_SERVICE) as ClipboardManager
                clipboard.setPrimaryClip(ClipData.newPlainText("enigma-log", text))
                Toast.makeText(this, "Panoya kopyalandı", Toast.LENGTH_SHORT).show()
            }
            .setNegativeButton("Kapat", null)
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

    private fun header(value: String): TextView =
        text(value, 16f, Color.parseColor("#4EC97E"))

    private fun spinner(items: List<String>): Spinner =
        Spinner(this).apply {
            adapter = ArrayAdapter(this@MainActivity, android.R.layout.simple_spinner_item, items)
                .apply { setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item) }
        }

    private fun slider(max: Int, start: Int, onChange: (Int) -> Unit): SeekBar =
        SeekBar(this).apply {
            this.max = max
            progress = start
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(bar: SeekBar?, value: Int, fromUser: Boolean) = onChange(value)
                override fun onStartTrackingTouch(bar: SeekBar?) {}
                override fun onStopTrackingTouch(bar: SeekBar?) {}
            })
        }

    private fun buildPanel(): ScrollView {
        val scroll = ScrollView(this)
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(48, 48, 48, 64)
            setBackgroundColor(Color.parseColor("#101014"))
        }

        column.addView(text("ENIGMA", 30f, Color.parseColor("#4EC97E")))
        column.addView(text("Android'de Minecraft Java, Rust ile yazılmış çalışma zamanı", 13f, Color.parseColor("#8A9A8F")))

        column.addView(text("Kullanıcı adı"))
        usernameField = EditText(this).apply {
            setText("Player")
            inputType = InputType.TYPE_CLASS_TEXT
            setTextColor(Color.WHITE)
        }
        column.addView(usernameField)

        column.addView(text("Sürüm"))
        versionSpinner = spinner(versions)
        versionSpinner.onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: AdapterView<*>?, view: View?, position: Int, id: Long) {
                fetchLoaderVersions()
            }
            override fun onNothingSelected(parent: AdapterView<*>?) {}
        }
        column.addView(versionSpinner)

        column.addView(text("Mod yükleyici"))
        loaderSpinner = spinner(LOADERS)
        loaderSpinner.onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: AdapterView<*>?, view: View?, position: Int, id: Long) {
                fetchLoaderVersions()
            }
            override fun onNothingSelected(parent: AdapterView<*>?) {}
        }
        column.addView(loaderSpinner)

        column.addView(text("Yükleyici sürümü"))
        loaderVersionSpinner = spinner(loaderVersions)
        column.addView(loaderVersionSpinner)
        loaderNote = text("", 11f, Color.parseColor("#5F6F64"))
        column.addView(loaderNote)

        downloadButton = Button(this).apply {
            text = "Sürümü indir (arka planda)"
            setOnClickListener { promptDownloadVersion() }
        }
        column.addView(downloadButton)

        column.addView(text("Görüntüleyici (renderer)"))
        rendererSpinner = spinner(listOf("gles", "gl4es", "zink"))
        column.addView(rendererSpinner)

        ramLabel = text("RAM: 2048 MB")
        column.addView(ramLabel)
        ramSeek = slider(70, 15) { value -> ramLabel.text = ramText(value) }
        column.addView(ramSeek)

        // ------------------------------------------------ game settings
        column.addView(header("Oyun ayarları"))
        column.addView(text(
            "Bu değerler oyun açılmadan önce options.txt dosyasına yazılır. " +
                "Oyun içinde değiştirsen bile bir sonraki açılışta bunlar geçerli olur.",
            12f,
            Color.parseColor("#5F6F64")
        ))

        forceOptionsBox = CheckBox(this).apply {
            text = "Ayarları zorla yaz"
            setTextColor(Color.parseColor("#E8F5EC"))
            isChecked = true
        }
        column.addView(forceOptionsBox)

        column.addView(text("Grafik"))
        graphicsSpinner = spinner(GRAPHICS)
        column.addView(graphicsSpinner)

        chunkLabel = text("Görüş mesafesi: 12 chunk")
        column.addView(chunkLabel)
        chunkSeek = slider(32, 12) { value -> chunkLabel.text = "Görüş mesafesi: $value chunk" }
        column.addView(chunkSeek)

        simLabel = text("Simülasyon mesafesi: 8 chunk")
        column.addView(simLabel)
        simSeek = slider(32, 8) { value -> simLabel.text = "Simülasyon mesafesi: $value chunk" }
        column.addView(simSeek)

        fpsLabel = text("FPS sınırı: 60 FPS")
        column.addView(fpsLabel)
        fpsSeek = slider(FPS.size - 1, 1) { value -> fpsLabel.text = "FPS sınırı: ${fpsText(value)}" }
        column.addView(fpsSeek)

        renderLabel = text("İşleme çözünürlüğü: %100")
        column.addView(renderLabel)
        renderSeek = slider(SCALES.size - 1, SCALES.size - 1) { value ->
            renderLabel.text = "İşleme çözünürlüğü: %${SCALES[value]}"
        }
        column.addView(renderSeek)

        column.addView(text("Pencere çözünürlüğü"))
        resolutionSpinner = spinner(RESOLUTIONS)
        column.addView(resolutionSpinner)

        optimizeBox = CheckBox(this).apply {
            text = "Performans modu (düşük RAM, sabit 60 FPS)"
            setTextColor(Color.parseColor("#E8F5EC"))
            setOnCheckedChangeListener { _, checked ->
                if (checked) applyPerformancePreset()
            }
        }
        column.addView(optimizeBox)

        // -------------------------------------------------------- mods
        column.addView(header("Modlar"))
        modsButton = Button(this).apply {
            text = "Mod yönetimi"
            setOnClickListener { showModsDialog() }
        }
        column.addView(modsButton)

        // ------------------------------------------------- java runtime
        column.addView(header("Java çalışma zamanı"))
        javaButton = Button(this).apply {
            setOnClickListener { showJavaDialog() }
        }
        column.addView(javaButton)

        scaleLabel = text("Kontrol boyutu: 1.00x")
        column.addView(scaleLabel)
        scaleSeek = slider(14, 4) { value ->
            scaleLabel.text = "Kontrol boyutu: ${"%.2f".format(0.6f + value * 0.1f)}x"
        }
        column.addView(scaleSeek)

        startButton = Button(this).apply {
            text = "BAŞLAT"
            setTextColor(Color.parseColor("#101014"))
            setBackgroundColor(Color.parseColor("#4EC97E"))
            setOnClickListener { start() }
        }
        column.addView(startButton, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = 32 })

        column.addView(Button(this).apply {
            text = "RUST OYUNU (native, deneysel)"
            setOnClickListener { startNative() }
        }, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT
        ).apply { topMargin = 12 })

        progressBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 1000
            visibility = View.GONE
        }
        column.addView(progressBar)

        statusText = text("", 13f, Color.parseColor("#8A9A8F"))
        column.addView(statusText)

        column.addView(Button(this).apply {
            text = "Hata günlüğü (tam)"
            setOnClickListener { showLogDialog() }
        })

        column.addView(text(
            "Sürüm dosyaları ilk başlatmada indirilir. Java çalışma zamanı APK içinde gelmez; " +
                "Java düğmesi ile sürümü seç, uygulama doğru olanı kendisi indirir.",
            12f,
            Color.parseColor("#5F6F64")
        ))

        scroll.addView(column)
        return scroll
    }

    // -------------------------------------------------------------- settings

    private fun fpsText(value: Int): String {
        val fps = FPS[value.coerceIn(0, FPS.size - 1)]
        return if (fps >= 260) "sınırsız" else "$fps FPS"
    }

    private fun ramText(value: Int): String {
        val mb = (value + 5) * 128
        return if (deviceRamMb > 0) "RAM: $mb MB (cihazda $deviceRamMb MB)" else "RAM: $mb MB"
    }

    private fun loadSettings() {
        val prefs = getSharedPreferences("enigma", MODE_PRIVATE)
        usernameField.setText(prefs.getString("username", "Player"))
        // Never hand the game more memory than the phone can spare.
        val info = ActivityManager.MemoryInfo()
        (getSystemService(ACTIVITY_SERVICE) as ActivityManager).getMemoryInfo(info)
        deviceRamMb = (info.totalMem / (1024 * 1024)).toInt()
        ramSeek.max = (((deviceRamMb / 4) / 128) - 5).coerceIn(3, 70)
        ramSeek.progress = prefs.getInt("ram", 15).coerceAtMost(ramSeek.max)
        scaleSeek.progress = prefs.getInt("scale", 4)
        chunkSeek.progress = prefs.getInt("chunks", 12)
        simSeek.progress = prefs.getInt("sim", 8)
        fpsSeek.progress = prefs.getInt("fps", 1)
        renderSeek.progress = prefs.getInt("render_scale", SCALES.size - 1)
        graphicsSpinner.setSelection(prefs.getInt("graphics", 0))
        resolutionSpinner.setSelection(prefs.getInt("resolution", 1))
        optimizeBox.isChecked = prefs.getBoolean("optimize", false)
        forceOptionsBox.isChecked = prefs.getBoolean("force_options", true)
        loaderSpinner.setSelection(prefs.getInt("loader", 0).coerceIn(0, LOADERS.size - 1))
        savedLoaderVersion = prefs.getString("loader_version", null)
        ramLabel.text = ramText(ramSeek.progress)
        scaleLabel.text = "Kontrol boyutu: ${"%.2f".format(0.6f + scaleSeek.progress * 0.1f)}x"
        chunkLabel.text = "Görüş mesafesi: ${chunkSeek.progress} chunk"
        simLabel.text = "Simülasyon mesafesi: ${simSeek.progress} chunk"
        fpsLabel.text = "FPS sınırı: ${fpsText(fpsSeek.progress)}"
        renderLabel.text = "İşleme çözünürlüğü: %${SCALES[renderSeek.progress.coerceIn(0, SCALES.size - 1)]}"
        updateJavaButton()
        updateModsButton()
    }

    private fun saveSettings() {
        getSharedPreferences("enigma", MODE_PRIVATE).edit()
            .putString("username", usernameField.text.toString().ifBlank { "Player" })
            .putInt("ram", ramSeek.progress)
            .putInt("scale", scaleSeek.progress)
            .putInt("chunks", chunkSeek.progress)
            .putInt("sim", simSeek.progress)
            .putInt("fps", fpsSeek.progress)
            .putInt("render_scale", renderSeek.progress)
            .putInt("graphics", graphicsSpinner.selectedItemPosition)
            .putInt("resolution", resolutionSpinner.selectedItemPosition)
            .putBoolean("optimize", optimizeBox.isChecked)
            .putBoolean("force_options", forceOptionsBox.isChecked)
            .putInt("loader", loaderSpinner.selectedItemPosition)
            .putString("loader_version", selectedLoaderVersion())
            .apply()
    }

    private fun resolution(): Pair<Int, Int> {
        val parts = (resolutionSpinner.selectedItem?.toString() ?: "1280x720").split("x")
        val width = parts.getOrNull(0)?.toIntOrNull() ?: 1280
        val height = parts.getOrNull(1)?.toIntOrNull() ?: 720
        return width to height
    }

    private fun configJson(): String {
        val config = JSONObject()
        val (width, height) = resolution()
        config.put("username", usernameField.text.toString().ifBlank { "Player" })
        config.put("version", versionSpinner.selectedItem?.toString() ?: "1.21.4")
        config.put("loader", loaderSpinner.selectedItem?.toString() ?: "vanilla")
        config.put("loader_version", selectedLoaderVersion() ?: JSONObject.NULL)
        config.put("ram_mb", (ramSeek.progress + 5) * 128)
        config.put("width", width)
        config.put("height", height)
        config.put("vsync", 0)
        config.put("renderer", rendererSpinner.selectedItem?.toString() ?: "gles")
        config.put("game_dir", File(filesDir, "game").absolutePath)
        config.put("control_scale", 0.6f + scaleSeek.progress * 0.1f)
        config.put("control_opacity", 0.55f)
        config.put("sensitivity", 1.0f)
        config.put("debug", false)
        config.put("render_scale", SCALES[renderSeek.progress.coerceIn(0, SCALES.size - 1)] / 100f)
        config.put("force_options", forceOptionsBox.isChecked)
        config.put("render_distance", chunkSeek.progress)
        config.put("simulation_distance", simSeek.progress)
        config.put("max_fps", FPS[fpsSeek.progress.coerceIn(0, FPS.size - 1)])
        val graphics = graphicsSpinner.selectedItemPosition - 1
        config.put("graphics", if (graphics >= 0) graphics else JSONObject.NULL)
        config.put("optimize", optimizeBox.isChecked)
        return config.toString()
    }

    // -------------------------------------------------------------- actions

    private fun start() {
        if (running) return
        saveSettings()
        val requiredJava = JavaRuntime.suggest(selectedMcVersion()).java
        val installedJava = JavaRuntime.installedJava(this)
        if (!JavaRuntime.installed(this) && !Assets.hasBundledRuntime(this)) {
            pendingStart = true
            showJavaDialog()
            Toast.makeText(this, "Java $requiredJava gerekli, önce Java çalışma zamanı kurun", Toast.LENGTH_LONG).show()
            return
        }
        if (installedJava != null && installedJava < requiredJava) {
            pendingStart = true
            showJavaDialog()
            Toast.makeText(this, "Seçili sürüm Java $requiredJava istiyor, kurulu Java $installedJava. Doğru sürümü kurun.", Toast.LENGTH_LONG).show()
            return
        }
        if (!isGameInstalled()) {
            val version = selectedMcVersion()
            AlertDialog.Builder(this)
                .setTitle("Oyun indirilmemiş")
                .setMessage(
                    "Seçili sürüm ($version) için oyun dosyaları bulunamadı. " +
                        "Önce 'Sürümü indir' ile indirin, sonra BAŞLAT'a basın."
                )
                .setPositiveButton("İndir") { _, _ -> promptDownloadVersion() }
                .setNegativeButton("Vazgeç", null)
                .show()
            Toast.makeText(this, "Oyun dosyaları yok, önce indirin", Toast.LENGTH_LONG).show()
            return
        }
        beginWork("Oyun hazırlanıyor")
        Native.nativeSetControls(0.6f + scaleSeek.progress * 0.1f, 0.55f)
        // The native side must know the renderer before the game view creates
        // its EGL context, so it can load Mesa (zink) or the system GLES driver.
        Native.nativeSetRenderer(rendererSpinner.selectedItem?.toString() ?: "gles")
        showGame()
        val config = configJson()
        val jreHome = JavaRuntime.jreDir(this).absolutePath
        thread(name = "enigma-prepare") {
            if (Assets.hasBundledRuntime(this) && !Assets.runtimeInstalled(this)) {
                ui.post { statusBar.text = "Java çalışma zamanı kuruluyor..." }
                Assets.install(this, "jre", JavaRuntime.jreDir(this))
            }
            if (Assets.hasBundledNatives(this)) {
                Assets.install(this, "natives", File(filesDir, "natives"))
            }
            // Java 25's JRE needs libc++_shared.so; keep an existing runtime
            // working after an APK upgrade even if it was installed earlier.
            runCatching {
                val cppSrc = File(applicationInfo.nativeLibraryDir, "libc++_shared.so")
                val cppDst = File(filesDir, "jre/lib/libc++_shared.so")
                if (cppSrc.isFile) {
                    cppDst.parentFile?.mkdirs()
                    cppSrc.copyTo(cppDst, overwrite = true)
                }
            }
            val started = Native.nativeStartGame(config, jreHome)
            if (!started) {
                ui.post {
                    Work.finish("Oyun başlatılamadı")
                    showPanel()
                    Toast.makeText(this, "Oyun başlatılamadı, günlüğe bak", Toast.LENGTH_LONG).show()
                }
            }
        }
        startPolling()
    }

    /** Starts the native Rust game mode. Needs no Java runtime and no game files. */
    private fun startNative() {
        if (running) return
        saveSettings()
        beginWork("Rust oyunu hazırlanıyor")
        Native.nativeSetControls(0.6f + scaleSeek.progress * 0.1f, 0.55f)
        // Native game draws with system OpenGL ES, so it needs no Mesa.
        Native.nativeSetRenderer("gles")
        showGame()
        val config = configJson()
        thread(name = "enigma-rust-game-start") {
            if (!Native.nativeStartNativeGame(config)) {
                ui.post {
                    Work.finish("Rust oyunu başlatılamadı")
                    showPanel()
                    Toast.makeText(this, "Rust oyunu başlatılamadı, günlüğe bak", Toast.LENGTH_LONG).show()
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
        statusBar.text = "Başlatılıyor..."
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
                    if (progress >= 0.99 || (!active && message.startsWith("Oyun kapandı"))) {
                        statusBar.visibility = View.GONE
                        progressBar.visibility = View.GONE
                    }
                    if (Work.active) Work.update(message, (progress * 100).toInt())
                    if (progress >= 0.98) Work.finish("Oyun açıldı")
                    if (!active && message == "Rust oyunu kapandı") {
                        Work.finish("Rust oyunu kapandı")
                        showPanel()
                        return
                    }
                    if (!active && message.startsWith("Hata")) {
                        Work.finish(message)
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

    // ------------------------------------------------------- loader versions

    private fun selectedLoaderVersion(): String? {
        val position = loaderVersionSpinner.selectedItemPosition
        return if (position <= 0) null else loaderVersions.getOrNull(position)
    }

    private fun setLoaderVersions(found: List<String>, note: String? = null) {
        loaderVersions.clear()
        loaderVersions.add("en son (otomatik)")
        loaderVersions.addAll(found)
        loaderVersionSpinner.adapter = ArrayAdapter(
            this,
            android.R.layout.simple_spinner_item,
            loaderVersions
        ).apply { setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item) }
        val saved = savedLoaderVersion
        if (saved != null && loaderVersions.contains(saved)) {
            loaderVersionSpinner.setSelection(loaderVersions.indexOf(saved))
        }
        loaderNote.text = note ?: when {
            found.isNotEmpty() -> "${found.size} sürüm bulundu"
            loaderSpinner.selectedItemPosition > 0 -> "Sürüm listesi alınamadı, en son sürüm kullanılır."
            else -> ""
        }
    }

    /** Asks the loader's own meta server which builds exist for this game version. */
    private fun fetchLoaderVersions() {
        if (!::loaderVersionSpinner.isInitialized) return
        val loader = loaderSpinner.selectedItem?.toString() ?: "vanilla"
        val version = versionSpinner.selectedItem?.toString() ?: return
        if (loader == "vanilla") {
            setLoaderVersions(emptyList())
            return
        }
        if (loadersFetching) return
        loadersFetching = true
        setLoaderVersions(emptyList(), "Yükleyici sürümleri alınıyor...")
        thread(name = "enigma-loaders") {
            val list = runCatching { fetchLoaderBuilds(loader, version) }.getOrDefault(emptyList())
            ui.post {
                loadersFetching = false
                setLoaderVersions(list)
            }
        }
    }

    private fun fetchLoaderBuilds(loader: String, version: String): List<String> {
        val body = when (loader) {
            "fabric" -> httpText("https://meta.fabricmc.net/v2/versions/loader/$version")
            "quilt" -> httpText("https://meta.quiltmc.org/v3/versions/loader/$version")
            else -> return emptyList()
        }
        val array = JSONArray(body)
        val out = mutableListOf<String>()
        for (i in 0 until array.length()) {
            val item = array.optJSONObject(i) ?: continue
            val build = item.optJSONObject("loader")?.optString("version").orEmpty()
            if (build.isNotEmpty()) out.add(build)
        }
        return out
    }

    private fun httpText(url: String): String {
        val connection = URL(url).openConnection() as HttpURLConnection
        connection.connectTimeout = 15000
        connection.readTimeout = 15000
        connection.setRequestProperty("User-Agent", "Enigma-Launcher")
        return connection.inputStream.bufferedReader().use { it.readText() }
    }

    // --------------------------------------------------------- background work

    /** Starts the foreground service so downloads survive a backgrounded app. */
    private fun beginWork(title: String) {
        Work.start(title)
        runCatching { startForegroundService(Intent(this, WorkService::class.java)) }
    }

    private fun percentOf(message: String): Int =
        Regex("%(\\d+)").find(message)?.groupValues?.get(1)?.toIntOrNull() ?: -1

    private fun applyPerformancePreset() {
        chunkSeek.progress = 8
        simSeek.progress = 5
        fpsSeek.progress = FPS.indexOf(60).coerceAtLeast(0)
        renderSeek.progress = SCALES.indexOf(70).coerceAtLeast(0)
        graphicsSpinner.setSelection(1)
        Toast.makeText(this, "Performans ayarları uygulandı", Toast.LENGTH_SHORT).show()
    }

    private fun askNotificationPermission() {
        if (Build.VERSION.SDK_INT < 33) return
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
        runCatching { requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), REQ_NOTIFY) }
    }

    // ------------------------------------------------------------ version files

    private fun selectedMcVersion(): String =
        versionSpinner.selectedItem?.toString()?.ifBlank { "1.21.4" } ?: "1.21.4"

    /** True when the client jar and version json of the selected game version exist. */
    private fun isGameInstalled(): Boolean {
        val mc = selectedMcVersion()
        val game = File(filesDir, "game")
        val jar = File(game, "versions/$mc/$mc.jar")
        val json = File(game, "versions/$mc/$mc.json")
        return jar.isFile && json.isFile
    }

    /** Asks which version to download, then starts the background download. */
    private fun promptDownloadVersion() {
        saveSettings()
        val version = selectedMcVersion()
        val loader = loaderSpinner.selectedItem?.toString() ?: "vanilla"
        val loaderVer = selectedLoaderVersion()
        AlertDialog.Builder(this)
            .setTitle("Sürümü indir")
            .setMessage(
                "İndirilecek sürüm: $version\n" +
                    "Yükleyici: $loader" +
                    (if (loaderVer != null) " ($loaderVer)" else "") +
                    "\n\nİndirme arka planda devam eder; ilerleme bildirimde görünür."
            )
            .setPositiveButton("İndir") { _, _ -> downloadVersion() }
            .setNegativeButton("Vazgeç", null)
            .show()
    }

    /** Downloads the selected version, loader and all files, with no game start. */
    private fun downloadVersion() {
        saveSettings()
        val dialog = progressDialog("Sürüm indiriliyor")
        beginWork("Sürüm indiriliyor")
        val config = configJson()
        thread(name = "enigma-download") {
            val started = runCatching { Native.nativeInstallGame(config) }.getOrDefault(false)
            if (!started) {
                ui.post {
                    finishProgress(dialog)
                    Work.finish("İndirme başlatılamadı")
                    Toast.makeText(this, "İndirme başlatılamadı", Toast.LENGTH_LONG).show()
                }
                return@thread
            }
            while (true) {
                val json = runCatching { JSONObject(Native.nativeStatus()) }.getOrNull()
                val message = json?.optString("message").orEmpty()
                val progress = json?.optDouble("progress", 0.0) ?: 0.0
                val active = json?.optBoolean("running") ?: false
                val percent = (progress * 100).toInt()
                ui.post {
                    showProgress(dialog, message, percent)
                    Work.update(message, percent)
                }
                if (!active) {
                    ui.post {
                        finishProgress(dialog)
                        val failed = message.startsWith("Hata")
                        Work.finish(message)
                        Toast.makeText(
                            this,
                            if (failed) message else "Sürüm indirildi",
                            Toast.LENGTH_LONG
                        ).show()
                    }
                    break
                }
                try {
                    Thread.sleep(500)
                } catch (interrupted: InterruptedException) {
                    break
                }
            }
        }
    }

    // ----------------------------------------------------------------- mods

    private fun updateModsButton() {
        if (!::modsButton.isInitialized) return
        modsButton.text = "Mod yönetimi (${Mods.enabledCount(this)} açık)"
    }

    private fun showModsDialog() {
        val mods = Mods.list(this)
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(32, 16, 32, 16)
        }
        if (mods.isEmpty()) {
            column.addView(text("Mod yok. 'Mod ekle' ile bir .jar seç.", 13f, Color.parseColor("#8A9A8F")))
        }
        lateinit var dialog: AlertDialog
        for (file in mods) {
            val enabled = file.name.endsWith(".jar")
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
            }
            val name = TextView(this).apply {
                text = (if (enabled) "[açık] " else "[kapalı] ") + file.name.removeSuffix(".disabled")
                textSize = 13f
                setTextColor(if (enabled) Color.parseColor("#E8F5EC") else Color.parseColor("#8A9A8F"))
                layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
            }
            val toggle = Button(this).apply {
                text = if (enabled) "Kapat" else "Aç"
                setOnClickListener {
                    Mods.setEnabled(file, !enabled)
                    dialog.dismiss()
                    updateModsButton()
                    showModsDialog()
                }
            }
            val remove = Button(this).apply {
                text = "Sil"
                setOnClickListener {
                    Mods.delete(file)
                    dialog.dismiss()
                    updateModsButton()
                    showModsDialog()
                }
            }
            row.addView(name)
            row.addView(toggle)
            row.addView(remove)
            column.addView(row)
        }

        dialog = AlertDialog.Builder(this)
            .setTitle("Modlar")
            .setView(ScrollView(this).apply { addView(column) })
            .setPositiveButton("Mod ekle", null)
            .setNegativeButton("Kapat", null)
            .create()
        dialog.show()
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener { pick(REQ_MOD) }
    }

    private fun pick(request: Int) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
        }
        startActivityForResult(intent, request)
    }

    private fun displayName(uri: Uri): String {
        runCatching {
            contentResolver.query(uri, null, null, null, null)?.use { cursor ->
                val index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (index >= 0 && cursor.moveToFirst()) {
                    return cursor.getString(index)
                }
            }
        }
        return uri.lastPathSegment ?: "file"
    }

    private fun importMod(uri: Uri) {
        thread(name = "enigma-mod") {
            val name = displayName(uri)
            val result = runCatching {
                val stream = contentResolver.openInputStream(uri)
                    ?: error("dosya açılamadı")
                Mods.install(this, name, stream)
            }
            ui.post {
                val message = result.fold(
                    onSuccess = { "Mod eklendi: ${it.name}" },
                    onFailure = { "Mod eklenemedi: ${it.message}" }
                )
                Toast.makeText(this, message, Toast.LENGTH_LONG).show()
                updateModsButton()
                showModsDialog()
            }
        }
    }

    // --------------------------------------------------------- java runtime

    private fun updateJavaButton() {
        if (!::javaButton.isInitialized) return
        val installed = JavaRuntime.installedJava(this)
        javaButton.text = when {
            installed != null -> "Java $installed kurulu (değiştir)"
            JavaRuntime.installed(this) -> "Java kurulu (değiştir)"
            else -> "Java indir (sürüm seç)"
        }
    }

    /** Lists the Java versions; one tap downloads and installs the right one. */
    private fun showJavaDialog() {
        val installed = JavaRuntime.installedJava(this)
        val suggested = JavaRuntime.suggest(versionSpinner.selectedItem?.toString() ?: "1.21.4")
        val abi = JavaRuntime.deviceAbi()

        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(32, 16, 32, 16)
        }
        column.addView(text(
            if (installed != null) {
                "Kurulu: Java $installed. Başka bir sürüm seçersen eskisinin yerine kurulur."
            } else {
                "Henüz Java kurulu değil. Cihazına uygun sürümü seç, uygulama indirip kurar."
            },
            13f,
            Color.parseColor("#8A9A8F")
        ))
        column.addView(text("Cihaz: $abi · Seçili oyun sürümü için önerilen: Java ${suggested.java}", 12f, Color.parseColor("#5F6F64")))

        lateinit var dialog: AlertDialog
        for (version in JavaRuntime.versions) {
            val supported = JavaRuntime.available(version)
            val mark = when {
                installed == version.java -> " (kurulu)"
                version.java == suggested.java -> " (önerilen)"
                else -> ""
            }
            val button = Button(this).apply {
                text = "${version.label} — ${version.note}$mark"
                isEnabled = supported
                setOnClickListener {
                    dialog.dismiss()
                    installJre(version)
                }
            }
            column.addView(button)
            if (!supported) {
                column.addView(text("Bu cihaz ($abi) için ${version.label} sürümü yok.", 11f, Color.parseColor("#5F6F64")))
            }
        }

        column.addView(Button(this).apply {
            text = "Dosyadan kur (.zip / .tar.xz)"
            setOnClickListener {
                dialog.dismiss()
                pick(REQ_JRE)
            }
        })
        column.addView(Button(this).apply {
            text = "İndirme adresinden kur"
            setOnClickListener {
                dialog.dismiss()
                askJreUrl()
            }
        })

        dialog = AlertDialog.Builder(this)
            .setTitle("Java sürümü")
            .setView(ScrollView(this).apply { addView(column) })
            .setNegativeButton("Kapat", null)
            .create()
        dialog.show()
    }

    private fun askJreUrl() {
        val field = EditText(this).apply {
            hint = "https://.../jre.tar.xz"
            inputType = InputType.TYPE_TEXT_VARIATION_URI
            setTextColor(Color.WHITE)
        }
        AlertDialog.Builder(this)
            .setTitle("Java indirme adresi")
            .setView(field)
            .setPositiveButton("İndir") { _, _ ->
                val url = field.text.toString().trim()
                if (url.isNotEmpty()) installJreFromUrl(url)
            }
            .setNegativeButton("Vazgeç", null)
            .show()
    }

    private fun progressDialog(title: String): AlertDialog {
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(32, 16, 32, 16)
        }
        val message = TextView(this).apply {
            text = "Başlıyor..."
            setTextColor(Color.parseColor("#E8F5EC"))
            textSize = 13f
        }
        val bar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progress = 0
        }
        column.addView(message)
        column.addView(bar)
        val dialog = AlertDialog.Builder(this)
            .setTitle(title)
            .setView(column)
            .setCancelable(false)
            .create()
        dialog.show()
        progressViews[dialog] = message to bar
        return dialog
    }

    private val progressViews = mutableMapOf<AlertDialog, Pair<TextView, ProgressBar>>()

    private fun showProgress(dialog: AlertDialog, message: String) {
        showProgress(dialog, message, percentOf(message))
    }

    private fun showProgress(dialog: AlertDialog, message: String, percent: Int) {
        val views = progressViews[dialog] ?: return
        views.first.text = message
        if (percent >= 0) views.second.progress = percent.coerceAtMost(100)
    }

    private fun finishProgress(dialog: AlertDialog) {
        progressViews.remove(dialog)
        dialog.dismiss()
    }

    private fun installJre(version: JavaRuntime.Version) {
        val dialog = progressDialog("${version.label} kuruluyor")
        beginWork("${version.label} indiriliyor")
        thread(name = "enigma-jre") {
            val result = runCatching {
                JavaRuntime.download(this, version) { message ->
                    ui.post {
                        showProgress(dialog, message)
                        Work.update(message, percentOf(message))
                    }
                }
            }
            ui.post {
                finishProgress(dialog)
                updateJavaButton()
                val message = result.fold(
                    onSuccess = { lib ->
                        if (lib != null) "${version.label} kuruldu" else "Arşivde Java bulunamadı"
                    },
                    onFailure = { "Java kurulamadı: ${it.message}" }
                )
                Work.finish(message)
                Toast.makeText(this, message, Toast.LENGTH_LONG).show()
                continuePendingStart(result.getOrNull() != null)
            }
        }
    }

    private fun installJreFromUrl(url: String) {
        val dialog = progressDialog("Java kuruluyor")
        beginWork("Java indiriliyor")
        thread(name = "enigma-jre") {
            val result = runCatching {
                JavaRuntime.installFromUrl(this, url) { message ->
                    ui.post {
                        showProgress(dialog, message)
                        Work.update(message, percentOf(message))
                    }
                }
            }
            ui.post {
                finishProgress(dialog)
                updateJavaButton()
                val message = result.fold(
                    onSuccess = { lib ->
                        if (lib != null) "Java kuruldu" else "Arşivde Java bulunamadı"
                    },
                    onFailure = { "Java kurulamadı: ${it.message}" }
                )
                Work.finish(message)
                Toast.makeText(this, message, Toast.LENGTH_LONG).show()
                continuePendingStart(result.getOrNull() != null)
            }
        }
    }

    private fun importJre(uri: Uri) {
        val dialog = progressDialog("Java kuruluyor")
        beginWork("Java arşivi kuruluyor")
        thread(name = "enigma-jre") {
            val result = runCatching {
                val stream = contentResolver.openInputStream(uri)
                    ?: error("dosya açılamadı")
                val name = displayName(uri)
                val file = File(cacheDir, name.ifBlank { "jre.zip" })
                file.outputStream().use { out -> stream.use { it.copyTo(out, 64 * 1024) } }
                JavaRuntime.installFile(this, file) { message ->
                    ui.post {
                        showProgress(dialog, message)
                        Work.update(message, percentOf(message))
                    }
                }.also { file.delete() }
            }
            ui.post {
                finishProgress(dialog)
                updateJavaButton()
                val message = result.fold(
                    onSuccess = { lib ->
                        if (lib != null) "Java kuruldu" else "Arşivde Java bulunamadı"
                    },
                    onFailure = { "Java kurulamadı: ${it.message}" }
                )
                Work.finish(message)
                Toast.makeText(this, message, Toast.LENGTH_LONG).show()
                continuePendingStart(result.getOrNull() != null)
            }
        }
    }

    /** Starts the game when the player pressed Başlat before installing Java. */
    private fun continuePendingStart(success: Boolean) {
        if (!pendingStart) return
        pendingStart = false
        if (success) start()
    }

    @Deprecated("Plain Activity, no AndroidX")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        val uri = data?.data ?: return
        if (resultCode != RESULT_OK) return
        when (requestCode) {
            REQ_MOD -> importMod(uri)
            REQ_JRE -> importJre(uri)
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
