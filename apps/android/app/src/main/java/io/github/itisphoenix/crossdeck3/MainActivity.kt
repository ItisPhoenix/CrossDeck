package io.github.itisphoenix.crossdeck3

import android.content.Intent
import android.content.Context
import android.content.ClipboardManager
import android.content.ClipData
import android.content.ClipDescription
import android.content.ActivityNotFoundException
import android.app.NotificationManager
import android.os.Build
import android.provider.Settings
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.Dp
import androidx.core.graphics.toColorInt
import androidx.core.net.toUri
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.json.JSONArray

private data class ClipItem(
    val id: String,
    val originDeviceId: String,
    val kind: String,
    val preview: String,
    val byteSize: Long,
    val createdAtMs: Long,
    val pinned: Boolean
) {
    companion object {
        fun parseList(json: String): List<ClipItem> {
            val array = JSONArray(json)
            return (0 until array.length()).map { i ->
                val o = array.getJSONObject(i)
                ClipItem(
                    id = o.getString("id"),
                    originDeviceId = o.optString("origin_device_id"),
                    kind = o.getString("kind"),
                    preview = o.optString("preview"),
                    byteSize = o.optLong("byte_size"),
                    createdAtMs = o.optLong("created_at_ms"),
                    pinned = o.optBoolean("pinned")
                )
            }
        }
    }
}

private data class Device(val id: String, val name: String, val address: String, val state: String, val trusted: Boolean)
private data class Pairing(val id: String, val name: String, val code: String, val confirmed: Boolean, val seconds: Int)
private data class Snapshot(val id: String, val name: String, val state: String, val devices: List<Device>, val pairing: Pairing?, val error: String?) {
    companion object {
        fun parse(json: String): Snapshot {
            val root = JSONObject(json)
            val devices = root.getJSONArray("devices").let { array -> (0 until array.length()).map { i ->
                val d = array.getJSONObject(i)
                Device(d.getString("id"), d.getString("name"), d.optString("address"), d.getString("state"), d.getBoolean("trusted"))
            } }
            val pairJson = root.optJSONObject("pairing")
            val pairing = pairJson?.let { Pairing(it.getString("id"), it.getString("name"), it.getString("code"), it.optBoolean("local_confirmed"), it.optInt("expires_in_seconds")) }
            val error = if (root.isNull("error")) null else root.optString("error").takeIf(String::isNotBlank)
            return Snapshot(root.getString("device_id"), root.getString("name"), root.getString("state"), devices, pairing, error)
        }
    }
}
private data class Metrics(val small: Dp, val medium: Dp, val large: Dp, val card: Dp, val surface: Dp)
private val LocalMetrics = staticCompositionLocalOf { Metrics(8.dp, 16.dp, 24.dp, 20.dp, 28.dp) }
private val CrossDeckFont = FontFamily(Font(R.font.inter_variable, FontWeight.W400), Font(R.font.inter_variable, FontWeight.W500), Font(R.font.inter_variable, FontWeight.W600), Font(R.font.inter_variable, FontWeight.W700))
private fun String.humanize() = when (this) {
    "TrustedOffline" -> "Paired · offline"
    "Discovering" -> "Looking nearby"
    "Connecting" -> "Reconnecting"
    "Pairing" -> "Verify both screens"
    "Unpaired" -> "Not paired"
    "Degraded" -> "Needs attention"
    else -> replace(Regex("([a-z])([A-Z])"), "$1 $2").replace('_', ' ')
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val app = application as CrossDeckApplication
        startForegroundService(Intent(this, ConnectionService::class.java))
        intent?.getStringExtra("text")?.let { text ->
            lifecycleScope.launch(Dispatchers.IO) {
                runCatching { app.clipboardSendText(text) }
            }
        }
        setContent {
            val systemDark = isSystemInDarkTheme()
            var darkOverride by rememberSaveable { mutableStateOf<Boolean?>(null) }
            val dark = darkOverride ?: systemDark
            var solid by rememberSaveable { mutableStateOf(false) }
            val brand = remember { JSONObject(assets.open("brand.json").bufferedReader().use { it.readText() }) }
            val tokens = remember { JSONObject(assets.open("tokens.json").bufferedReader().use { it.readText() }) }
            val colors = tokens.getJSONObject(if (dark) "dark" else "light")
            fun color(key: String) = Color(colors.getString(key).toColorInt())
            val accent = Color(brand.getString("accent").toColorInt())
            val metrics = remember(tokens) { Metrics(tokens.getJSONObject("spacing").getInt("small").dp, tokens.getJSONObject("spacing").getInt("medium").dp, tokens.getJSONObject("spacing").getInt("large").dp, tokens.getJSONObject("radius").getInt("card").dp, tokens.getJSONObject("radius").getInt("surface").dp) }
            var snapshot by remember { mutableStateOf<Snapshot?>(null) }
            DisposableEffect(snapshot?.state) {
                if (snapshot?.state in setOf("Pairing", "Discovering")) window.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                onDispose { window.clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
            }
            var error by remember { mutableStateOf<String?>(null) }
            var tab by remember { mutableIntStateOf(2) }
            var activityVisible by remember { mutableStateOf(false) }
            var openedPairingWindow by remember { mutableStateOf(false) }
            val lifecycleOwner = LocalLifecycleOwner.current
            DisposableEffect(lifecycleOwner) {
                val observer = LifecycleEventObserver { _, event ->
                    if (event == Lifecycle.Event.ON_START) { activityVisible = true; openedPairingWindow = false }
                    if (event == Lifecycle.Event.ON_STOP) activityVisible = false
                }
                lifecycleOwner.lifecycle.addObserver(observer)
                onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
            }
            val context = LocalContext.current
            val coroutineScope = rememberCoroutineScope()
            DisposableEffect(Unit) {
                val cb = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                val listener = ClipboardManager.OnPrimaryClipChangedListener {
                    val clip = cb.primaryClip ?: return@OnPrimaryClipChangedListener
                    if (clip.itemCount > 0) {
                        val desc = clip.description
                        if (desc.label == "CrossDeck") return@OnPrimaryClipChangedListener

                        val isSensitive = if (Build.VERSION.SDK_INT >= 33) {
                            desc.extras?.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE, false) == true
                        } else false
                        if (isSensitive) return@OnPrimaryClipChangedListener

                        val item = clip.getItemAt(0)
                        val uri = item.uri
                        if (uri != null) {
                            val mime = context.contentResolver.getType(uri) ?: ""
                            if (mime.startsWith("image/") || uri.toString().contains("image")) {
                                coroutineScope.launch(Dispatchers.IO) {
                                    runCatching {
                                        val bytes = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                                        if (bytes != null && bytes.isNotEmpty() && bytes.size <= 5 * 1024 * 1024) {
                                            app.clipboardSendImage(mime.ifEmpty { "image/png" }, bytes, null, null)
                                        }
                                    }
                                }
                                return@OnPrimaryClipChangedListener
                            }
                        }

                        if (desc.hasMimeType(ClipDescription.MIMETYPE_TEXT_HTML)) {
                            val html = item.htmlText
                            val plain = item.text?.toString()
                            if (!html.isNullOrBlank()) {
                                if (html == ConnectionService.lastAppliedText && System.currentTimeMillis() - ConnectionService.lastAppliedTime < 5000) return@OnPrimaryClipChangedListener
                                coroutineScope.launch(Dispatchers.IO) {
                                    runCatching { app.clipboardSendHtml(html, plain) }
                                }
                                return@OnPrimaryClipChangedListener
                            }
                        }

                        val text = item.text?.toString() ?: uri?.toString()
                        if (!text.isNullOrBlank()) {
                            if (text == ConnectionService.lastAppliedText && System.currentTimeMillis() - ConnectionService.lastAppliedTime < 5000) return@OnPrimaryClipChangedListener
                            coroutineScope.launch(Dispatchers.IO) {
                                runCatching { app.clipboardSendText(text) }
                            }
                        }
                    }
                }
                cb.addPrimaryClipChangedListener(listener)
                onDispose { cb.removePrimaryClipChangedListener(listener) }
            }
            LaunchedEffect(Unit) {
                while (isActive) {
                    runCatching { withContext(Dispatchers.IO) { Snapshot.parse(app.snapshot()) } }.onSuccess { snapshot = it; error = null }.onFailure { error = it.message ?: "Unable to read device state" }
                    delay(900)
                }
            }
            LaunchedEffect(activityVisible, snapshot?.state) {
                if (activityVisible && snapshot?.state == "Unpaired" && !openedPairingWindow) {
                    openedPairingWindow = true
                    runCatching { withContext(Dispatchers.IO) { app.command("""{"action":"discover"}""") } }
                        .onFailure { error = it.message ?: "Could not start nearby pairing" }
                }
            }
            CompositionLocalProvider(LocalMetrics provides metrics) {
            MaterialTheme(colorScheme = if (dark) darkColorScheme(primary = accent, background = color("background"), surface = color("surface"), onSurface = color("text"), onSurfaceVariant = color("muted")) else lightColorScheme(primary = accent, background = color("background"), surface = color("surface"), onSurface = color("text"), onSurfaceVariant = color("muted"))) {
                ProvideTextStyle(MaterialTheme.typography.bodyLarge.copy(fontFamily = CrossDeckFont)) {
                Surface(Modifier.fillMaxSize(), color = color("background")) {
                    Box {
                        if (!solid) Box(Modifier.align(Alignment.TopEnd).size(220.dp).blur(54.dp).background(Brush.radialGradient(listOf(accent.copy(alpha = .22f), Color.Transparent))))
                        Scaffold(containerColor = Color.Transparent, bottomBar = {
                            NavigationBar {
                                listOf("Link", "Deck", "Devices", "Settings").forEachIndexed { i, label ->
                                    NavigationBarItem(selected = tab == i, onClick = { tab = i }, icon = { Text(listOf("⌂", "▦", "◉", "⚙")[i], style = MaterialTheme.typography.titleMedium) }, label = { Text(label) })
                                }
                            }
                        }) { padding ->
                            when (tab) {
                                0 -> LinkScreen(snapshot, error, app, color("surface"), color("muted"), Modifier.padding(padding))
                                2 -> DevicesScreen(snapshot, error, app, color("surface"), color("muted"), Modifier.padding(padding))
                                3 -> SettingsScreen(app, dark, darkOverride == null, solid, { darkOverride = it }, { darkOverride = null }, { solid = it }, Modifier.padding(padding))
                                else -> SimpleScreen("Deck", Modifier.padding(padding))
                            }
                        }
                    }
                }
                }
            }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        val text = intent.getStringExtra("text")
        if (!text.isNullOrBlank()) {
            android.util.Log.i("CrossDeckClip", "onNewIntent sending clip length=${text.length}")
            val app = application as CrossDeckApplication
            lifecycleScope.launch(Dispatchers.IO) {
                runCatching { app.clipboardSendText(text) }
            }
        }
    }
}

@Composable private fun LinkScreen(
    s: Snapshot?,
    loadError: String?,
    app: CrossDeckApplication,
    card: Color,
    muted: Color,
    modifier: Modifier = Modifier
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val metrics = LocalMetrics.current
    var sendText by remember { mutableStateOf("") }
    var searchQuery by remember { mutableStateOf("") }
    var kindFilter by remember { mutableStateOf<String?>(null) }
    var pinnedOnly by remember { mutableStateOf(false) }
    var clipList by remember { mutableStateOf<List<ClipItem>>(emptyList()) }
    var clipError by remember { mutableStateOf<String?>(null) }
    var copiedId by remember { mutableStateOf<String?>(null) }

    fun loadHistory() {
        scope.launch(Dispatchers.IO) {
            runCatching {
                val json = app.clipboardHistory(searchQuery, kindFilter, pinnedOnly, 100)
                ClipItem.parseList(json)
            }.onSuccess {
                withContext(Dispatchers.Main) { clipList = it; clipError = null }
            }.onFailure {
                withContext(Dispatchers.Main) { clipError = it.message }
            }
        }
    }

    LaunchedEffect(searchQuery, kindFilter, pinnedOnly) {
        loadHistory()
    }

    LaunchedEffect(Unit) {
        while (isActive) {
            delay(1500)
            loadHistory()
        }
    }

    LazyColumn(
        modifier.fillMaxSize().statusBarsPadding(),
        contentPadding = PaddingValues(metrics.large),
        verticalArrangement = Arrangement.spacedBy(metrics.small * 2)
    ) {
        item {
            Text("LINK · CLIPBOARD", style = MaterialTheme.typography.labelLarge, color = muted)
            Text("Live Clipboard", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.SemiBold)
            Spacer(Modifier.height(10.dp))
            Surface(color = card, shape = RoundedCornerShape(metrics.surface)) {
                Row(
                    Modifier.fillMaxWidth().padding(metrics.medium),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(metrics.small * 2)
                ) {
                    Surface(
                        color = MaterialTheme.colorScheme.primary.copy(alpha = .14f),
                        shape = RoundedCornerShape(18.dp),
                        modifier = Modifier.size(46.dp)
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Text("📋", style = MaterialTheme.typography.titleLarge)
                        }
                    }
                    Column(Modifier.weight(1f)) {
                        Text(
                            if (s?.devices?.any { it.state == "Connected" } == true) "Sync Active" else "Ready (Offline)",
                            style = MaterialTheme.typography.titleMedium
                        )
                        Text(
                            s?.devices?.firstOrNull { it.state == "Connected" }?.let { "Connected to ${it.name}" }
                                ?: "Copies sync when connected to your PC",
                            style = MaterialTheme.typography.bodyMedium,
                            color = muted
                        )
                    }
                    Text(
                        if (s?.devices?.any { it.state == "Connected" } == true) "●" else "○",
                        color = MaterialTheme.colorScheme.primary,
                        style = MaterialTheme.typography.titleLarge
                    )
                }
            }
        }

        // Privacy note
        item {
            Surface(
                color = card.copy(alpha = 0.6f),
                shape = RoundedCornerShape(metrics.card),
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    Modifier.padding(metrics.medium),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(metrics.small)
                ) {
                    Text("🛡️", style = MaterialTheme.typography.bodyMedium)
                    Text(
                        "Sensitive content (passwords, credit cards, private markers) is never synced.",
                        style = MaterialTheme.typography.bodySmall,
                        color = muted
                    )
                }
            }
        }

        // Quick text send card
        item {
            Surface(color = card, shape = RoundedCornerShape(metrics.card)) {
                Column(
                    Modifier.fillMaxWidth().padding(metrics.medium),
                    verticalArrangement = Arrangement.spacedBy(metrics.small)
                ) {
                    Text("Quick Send", style = MaterialTheme.typography.titleMedium)
                    OutlinedTextField(
                        value = sendText,
                        onValueChange = { sendText = it },
                        placeholder = { Text("Type text to sync to PC...") },
                        modifier = Modifier.fillMaxWidth(),
                        singleLine = false,
                        maxLines = 3
                    )
                    Row(
                        Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.End
                    ) {
                        Button(
                            onClick = {
                                if (sendText.isNotBlank()) {
                                    val t = sendText
                                    sendText = ""
                                    scope.launch(Dispatchers.IO) {
                                        runCatching { app.clipboardSendText(t) }
                                        loadHistory()
                                    }
                                }
                            },
                            enabled = sendText.isNotBlank()
                        ) {
                            Text("Send to PC")
                        }
                    }
                }
            }
        }

        // Search & Filters
        item {
            Column(verticalArrangement = Arrangement.spacedBy(metrics.small)) {
                OutlinedTextField(
                    value = searchQuery,
                    onValueChange = { searchQuery = it },
                    placeholder = { Text("Search clipboard history...") },
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true
                )
                Row(
                    horizontalArrangement = Arrangement.spacedBy(metrics.small),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    FilterChip(
                        selected = kindFilter == null && !pinnedOnly,
                        onClick = { kindFilter = null; pinnedOnly = false },
                        label = { Text("All") }
                    )
                    FilterChip(
                        selected = kindFilter == "text",
                        onClick = { kindFilter = if (kindFilter == "text") null else "text" },
                        label = { Text("Text") }
                    )
                    FilterChip(
                        selected = kindFilter == "link",
                        onClick = { kindFilter = if (kindFilter == "link") null else "link" },
                        label = { Text("Link") }
                    )
                    FilterChip(
                        selected = pinnedOnly,
                        onClick = { pinnedOnly = !pinnedOnly },
                        label = { Text("📌 Pinned") }
                    )
                }
            }
        }

        if (clipError != null) {
            item { MessageCard("Error: $clipError", card, MaterialTheme.colorScheme.error) }
        }

        if (clipList.isEmpty()) {
            item {
                Surface(color = card, shape = RoundedCornerShape(metrics.card)) {
                    Box(Modifier.fillMaxWidth().padding(metrics.large), contentAlignment = Alignment.Center) {
                        Text("No clipboard history items found.", color = muted)
                    }
                }
            }
        }

        items(clipList, key = { it.id }) { item ->
            Surface(
                color = card,
                shape = RoundedCornerShape(metrics.card),
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(Modifier.fillMaxWidth().padding(metrics.medium)) {
                    Row(
                        Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Surface(
                            color = MaterialTheme.colorScheme.primary.copy(alpha = 0.1f),
                            shape = RoundedCornerShape(8.dp)
                        ) {
                            Text(
                                item.kind.uppercase(),
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)
                            )
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            IconButton(
                                onClick = {
                                    scope.launch(Dispatchers.IO) {
                                        runCatching {
                                            app.command("""{"action":"pin_clipboard","id":"${item.id}","pinned":${!item.pinned}}""")
                                        }
                                        loadHistory()
                                    }
                                },
                                modifier = Modifier.size(32.dp)
                            ) {
                                Text(if (item.pinned) "📌" else "📍", style = MaterialTheme.typography.bodySmall)
                            }
                            IconButton(
                                onClick = {
                                    scope.launch(Dispatchers.IO) {
                                        runCatching {
                                            val json = app.clipboardGet(item.id)
                                            val root = org.json.JSONObject(json)
                                            val payload = root.optJSONObject("payload")
                                            val textToCopy = when {
                                                payload?.has("Text") == true -> payload.getString("Text")
                                                payload?.has("Link") == true -> payload.getString("Link")
                                                payload?.has("Html") == true -> {
                                                    val h = payload.optJSONObject("Html")
                                                    h?.optString("plain_text")?.takeIf { it.isNotBlank() } ?: h?.optString("html")
                                                }
                                                payload?.has("type") == true -> when (payload.getString("type")) {
                                                    "text", "link" -> payload.optString("data", payload.optString("content"))
                                                    "html" -> payload.optJSONObject("data")?.optString("plain")
                                                    else -> null
                                                }
                                                else -> root.optString("preview").takeIf { it.isNotBlank() }
                                            }
                                            if (textToCopy != null) {
                                                withContext(Dispatchers.Main) {
                                                    val cb = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                                                    cb.setPrimaryClip(ClipData.newPlainText("CrossDeck", textToCopy))
                                                    copiedId = item.id
                                                    Toast.makeText(context, "Copied to clipboard", Toast.LENGTH_SHORT).show()
                                                }
                                            }
                                        }
                                    }
                                },
                                modifier = Modifier.size(32.dp)
                            ) {
                                Text(if (copiedId == item.id) "✓" else "📋", style = MaterialTheme.typography.bodySmall)
                            }
                            IconButton(
                                onClick = {
                                    scope.launch(Dispatchers.IO) {
                                        runCatching {
                                            app.command("""{"action":"delete_clipboard","id":"${item.id}"}""")
                                        }
                                        loadHistory()
                                    }
                                },
                                modifier = Modifier.size(32.dp)
                            ) {
                                Text("✕", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
                            }
                        }
                    }
                    Spacer(Modifier.height(8.dp))
                    Text(
                        item.preview,
                        style = MaterialTheme.typography.bodyMedium,
                        maxLines = 4
                    )
                }
            }
        }
    }
}

@Composable private fun DevicesScreen(s: Snapshot?, loadError: String?, app: CrossDeckApplication, card: Color, muted: Color, modifier: Modifier = Modifier) {
    var busy by remember { mutableStateOf(false) }
    var failure by remember { mutableStateOf<String?>(null) }
    var revoking by remember { mutableStateOf<Device?>(null) }
    var renameOpen by remember { mutableStateOf(false) }
    var newName by remember(s?.name) { mutableStateOf(s?.name.orEmpty()) }
    val context = LocalContext.current
    val metrics = LocalMetrics.current
    Box(modifier.fillMaxSize()) {
    LazyColumn(Modifier.fillMaxSize().statusBarsPadding(), contentPadding = PaddingValues(metrics.large), verticalArrangement = Arrangement.spacedBy(metrics.small * 2)) {
        item { Text("Devices", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.SemiBold); Text("Pair only after both screens show the same code.", color = muted) }
        if (s != null) item {
            Surface(color = card, shape = RoundedCornerShape(metrics.card)) {
                Row(Modifier.fillMaxWidth().padding(metrics.medium), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) { Text("This phone", style = MaterialTheme.typography.labelMedium, color = muted); Text(s.name, style = MaterialTheme.typography.titleMedium) }
                    TextButton(onClick = { newName = s.name; renameOpen = true }) { Text("Rename") }
                }
            }
        }
        item {
            Button(enabled = !busy, onClick = { busy = true; failure = null; (context as ComponentActivity).lifecycleScope.launch { runCatching { withContext(Dispatchers.IO) { app.command("""{"action":"discover"}""") } }.onFailure { failure = it.message }.also { busy = false } } }, modifier = Modifier.fillMaxWidth().height(54.dp)) { Text(if (busy) "Searching nearby…" else "Find a device") }
        }
        if (loadError != null) item { MessageCard(loadError, card, muted) }
        if (failure != null) item { MessageCard(failure!!, card, muted) }
        if (s?.pairing != null) item {
            val p = s.pairing
            Surface(color = card, shape = RoundedCornerShape(metrics.surface)) {
                Column(Modifier.fillMaxWidth().padding(metrics.large), verticalArrangement = Arrangement.spacedBy(metrics.small * 2)) {
                    Text("Verify this device", style = MaterialTheme.typography.titleLarge)
                    Text("Pairing with ${p.name}. Compare this number on both devices.", color = muted)
                    Text(p.code, style = MaterialTheme.typography.displayMedium, color = MaterialTheme.colorScheme.primary)
                    Text("Expires in ${p.seconds}s${if (p.confirmed) " · confirmed here" else " · waiting for your confirmation"}", color = muted)
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Button(enabled = !p.confirmed, onClick = { (context as ComponentActivity).lifecycleScope.launch { runCatching { withContext(Dispatchers.IO) { app.command(JSONObject().put("action", "confirm").put("id", p.id).toString()) } }.onFailure { failure = it.message } } }, modifier = Modifier.weight(1f)) { Text("Codes match") }
                        OutlinedButton(onClick = { (context as ComponentActivity).lifecycleScope.launch { runCatching { withContext(Dispatchers.IO) { app.command(JSONObject().put("action", "reject").put("id", p.id).toString()) } }.onFailure { failure = it.message } } }) { Text("Reject") }
                    }
                    Text("The other device must confirm too. No data is shared until both sides agree.", style = MaterialTheme.typography.bodySmall, color = muted)
                }
            }
        }
        val devices = s?.devices.orEmpty()
        if (s != null && devices.isEmpty()) item { MessageCard("No trusted devices yet. Keep both apps open and tap Find a device.", card, muted) }
        items(devices, key = { it.id }) { d ->
            Surface(color = card, shape = RoundedCornerShape(metrics.card)) {
                Column(Modifier.fillMaxWidth().padding(metrics.medium), verticalArrangement = Arrangement.spacedBy(metrics.small)) {
                    Text(d.name, style = MaterialTheme.typography.titleMedium)
                    Text("${d.state.humanize()} · ${d.address.ifBlank { "Nearby" }}", color = muted)
                    Text(if (d.trusted) "Trusted on this phone" else "Not trusted", style = MaterialTheme.typography.labelMedium, color = muted)
                    if (d.trusted) TextButton(onClick = { revoking = d }) { Text("Revoke trust") }
                    else Button(enabled = !busy, onClick = {
                        busy = true
                        failure = null
                        (context as ComponentActivity).lifecycleScope.launch {
                            runCatching { withContext(Dispatchers.IO) { app.command(JSONObject().put("action", "pair").put("id", d.id).toString()) } }
                                .onFailure { failure = it.message }
                                .also { busy = false }
                        }
                    }, modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Pair with ${d.name}" }) { Text("Pair device") }
                }
            }
        }
    }
    revoking?.let { device -> AlertDialog(
        onDismissRequest = { revoking = null },
        title = { Text("Revoke ${device.name}?") },
        text = { Text("This removes this phone’s saved trust and closes its active connection. You can pair again later.") },
        confirmButton = { TextButton(onClick = { revoking = null; (context as ComponentActivity).lifecycleScope.launch { runCatching { withContext(Dispatchers.IO) { app.command(JSONObject().put("action", "revoke").put("id", device.id).toString()) } }.onFailure { failure = it.message } } }) { Text("Revoke device") } },
        dismissButton = { TextButton(onClick = { revoking = null }) { Text("Keep trusted") } }
    ) }
    if (renameOpen) AlertDialog(
        onDismissRequest = { renameOpen = false },
        title = { Text("Name this phone") },
        text = { OutlinedTextField(value = newName, onValueChange = { if (it.length <= 64) newName = it }, label = { Text("Device name") }, singleLine = true) },
        confirmButton = { TextButton(enabled = newName.isNotBlank(), onClick = { (context as ComponentActivity).lifecycleScope.launch { runCatching { withContext(Dispatchers.IO) { app.command(JSONObject().put("action", "rename").put("name", newName).toString()) } }.onSuccess { renameOpen = false }.onFailure { failure = it.message } } }) { Text("Save name") } },
        dismissButton = { TextButton(onClick = { renameOpen = false }) { Text("Cancel") } }
    )
    }
}

@Composable private fun MessageCard(text: String, card: Color, muted: Color) { val metrics = LocalMetrics.current; Surface(color = card, shape = RoundedCornerShape(metrics.card)) { Text(text, Modifier.fillMaxWidth().padding(metrics.medium), color = muted) } }
@Composable private fun SimpleScreen(title: String, modifier: Modifier = Modifier) { Column(modifier.fillMaxSize().statusBarsPadding().padding(LocalMetrics.current.large), verticalArrangement = Arrangement.Center) { Text(title, style = MaterialTheme.typography.headlineLarge); Text("This space is being built after secure pairing.", color = MaterialTheme.colorScheme.onSurfaceVariant) } }

@Composable private fun SettingsScreen(app: CrossDeckApplication, dark: Boolean, followsSystem: Boolean, solid: Boolean, setDark: (Boolean) -> Unit, followSystem: () -> Unit, setSolid: (Boolean) -> Unit, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val metrics = LocalMetrics.current
    var nearbyStatus by remember { mutableStateOf(app.nearbyStatus()) }
    val notificationManager = remember { context.getSystemService(NotificationManager::class.java) }
    var notificationPermissionGranted by remember { mutableStateOf(Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || context.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) == android.content.pm.PackageManager.PERMISSION_GRANTED) }
    var notificationsEnabled by remember { mutableStateOf(notificationManager.areNotificationsEnabled() && notificationPermissionGranted) }
    var notificationRequestAttempted by rememberSaveable { mutableStateOf(false) }
    val nearbyPermissions = remember { arrayOf(android.Manifest.permission.BLUETOOTH_SCAN, android.Manifest.permission.BLUETOOTH_ADVERTISE, android.Manifest.permission.BLUETOOTH_CONNECT) }
    val nearbyPermissionRequest = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { result ->
        if (result.values.all { it }) context.startForegroundService(Intent(context, ConnectionService::class.java).setAction(ConnectionService.ACTION_REFRESH_NEARBY))
        else app.setNearbyStatus("Nearby device permission was not granted")
    }
    val notificationPermissionRequest = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        notificationRequestAttempted = true
        notificationPermissionGranted = granted
        notificationsEnabled = granted && notificationManager.areNotificationsEnabled()
    }
    LaunchedEffect(app) {
        while (isActive) {
            nearbyStatus = app.nearbyStatus()
            notificationPermissionGranted = Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || context.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) == android.content.pm.PackageManager.PERMISSION_GRANTED
            notificationsEnabled = notificationManager.areNotificationsEnabled() && notificationPermissionGranted
            delay(900)
        }
    }
    Column(modifier.fillMaxSize().statusBarsPadding().verticalScroll(rememberScrollState()).padding(metrics.large), verticalArrangement = Arrangement.spacedBy(metrics.medium)) {
        Text("Settings", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.SemiBold)
        Text("Appearance", style = MaterialTheme.typography.titleLarge)
        Row(verticalAlignment = Alignment.CenterVertically) { Column(Modifier.weight(1f)) { Text("Dark theme"); Text("Use darker surfaces", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }; Switch(checked = dark, onCheckedChange = setDark) }
        TextButton(onClick = followSystem, enabled = !followsSystem) { Text(if (followsSystem) "Following device theme" else "Use device theme") }
        Row(verticalAlignment = Alignment.CenterVertically) { Column(Modifier.weight(1f)) { Text("Solid surfaces"); Text("Reduce decorative transparency", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }; Switch(checked = solid, onCheckedChange = setSolid) }
        Text("CrossDeck reconnects automatically after Android has rejoined WiFi. Radio setup can take a few seconds.", color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text("Nearby discovery", style = MaterialTheme.typography.titleLarge)
        Text("Optional Bluetooth scan and advertisement carry only the generic CrossDeck service ID. They never identify or trust a device; encrypted pairing still needs both screens.", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(nearbyStatus, color = MaterialTheme.colorScheme.onSurfaceVariant)
        OutlinedButton(onClick = {
            if (nearbyPermissions.all { context.checkSelfPermission(it) == android.content.pm.PackageManager.PERMISSION_GRANTED }) context.startForegroundService(Intent(context, ConnectionService::class.java).setAction(ConnectionService.ACTION_REFRESH_NEARBY))
            else nearbyPermissionRequest.launch(nearbyPermissions)
        }, modifier = Modifier.fillMaxWidth()) { Text(if (nearbyStatus == "Nearby discovery active") "Refresh nearby discovery" else "Enable nearby discovery") }
        if (nearbyStatus == "Bluetooth is off") OutlinedButton(onClick = { context.startActivity(Intent(Settings.ACTION_BLUETOOTH_SETTINGS)) }, modifier = Modifier.fillMaxWidth()) { Text("Open Bluetooth settings") }
        Text("Android and some phone makers limit background work. These links open system settings; CrossDeck cannot change those permissions for you.", color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text("CrossDeck uses a quiet persistent notification to show its background connection status. Android 13 and later needs notification permission for it to appear in the notification shade.", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text("Connection notification: ${if (notificationsEnabled) "enabled" else if (!notificationPermissionGranted) "permission not granted" else "disabled in system settings"}", color = MaterialTheme.colorScheme.onSurfaceVariant)
        OutlinedButton(onClick = {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !notificationPermissionGranted && !notificationRequestAttempted) {
                notificationPermissionRequest.launch(android.Manifest.permission.POST_NOTIFICATIONS)
            } else {
                val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
                try { context.startActivity(intent) }
                catch (_: ActivityNotFoundException) { context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:${context.packageName}".toUri())) }
            }
        }, modifier = Modifier.fillMaxWidth()) {
            Text(if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !notificationPermissionGranted && !notificationRequestAttempted) "Allow notifications" else "Notification settings")
        }
        OutlinedButton(onClick = { context.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)) }, modifier = Modifier.fillMaxWidth()) { Text("Review battery restrictions") }
        OutlinedButton(onClick = { context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:${context.packageName}".toUri())) }, modifier = Modifier.fillMaxWidth()) { Text("Notifications and app permissions") }
        Text("For automatic startup, check your phone maker’s Autostart setting if available. Its location and behavior vary by model.", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}
