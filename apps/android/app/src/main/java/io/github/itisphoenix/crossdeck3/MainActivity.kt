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
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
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

import io.github.itisphoenix.crossdeck3.ui.theme.*
import io.github.itisphoenix.crossdeck3.ui.components.*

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
    private var onSharePathsListener: ((List<String>) -> Unit)? = null

    private fun handleIncomingShare(intent: Intent?) {
        if (intent == null) return
        val uris = when (intent.action) {
            Intent.ACTION_SEND -> {
                val uri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM, android.net.Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_STREAM)
                }
                listOfNotNull(uri)
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                val list = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, android.net.Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
                }
                list ?: emptyList()
            }
            else -> emptyList()
        }
        if (uris.isEmpty()) return

        lifecycleScope.launch(Dispatchers.IO) {
            val stagingDir = java.io.File(cacheDir, "transfer_staging").apply { mkdirs() }
            val paths = uris.mapNotNull { uri ->
                runCatching {
                    val name = queryFileName(this@MainActivity, uri) ?: "shared_${System.currentTimeMillis()}"
                    val target = java.io.File(stagingDir, name)
                    contentResolver.openInputStream(uri)?.use { input ->
                        target.outputStream().use { output -> input.copyTo(output) }
                    }
                    target.absolutePath
                }.getOrNull()
            }
            if (paths.isNotEmpty()) {
                withContext(Dispatchers.Main) {
                    onSharePathsListener?.invoke(paths)
                }
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val app = application as CrossDeckApplication
        startForegroundService(Intent(this, ConnectionService::class.java))
        intent?.getStringExtra("text")?.let { text ->
            lifecycleScope.launch(Dispatchers.IO) {
                runCatching { app.clipboardSendText(text) }
            }
        }
        handleIncomingShare(intent)

        setContent {
            var themeMode by rememberSaveable { mutableStateOf(ThemeMode.SYSTEM) }
            var selectedAccentHex by rememberSaveable { mutableStateOf("#4568DC") }
            var solid by rememberSaveable { mutableStateOf(false) }

            var snapshot by remember { mutableStateOf<Snapshot?>(null) }
            var error by remember { mutableStateOf<String?>(null) }
            var tab by rememberSaveable { mutableIntStateOf(0) }
            var activityVisible by remember { mutableStateOf(false) }
            var openedPairingWindow by remember { mutableStateOf(false) }
            var pendingSharedPaths by remember { mutableStateOf<List<String>?>(null) }

            DisposableEffect(Unit) {
                onSharePathsListener = { paths ->
                    pendingSharedPaths = paths
                    tab = 2
                }
                onDispose { onSharePathsListener = null }
            }

            DisposableEffect(snapshot?.state) {
                if (snapshot?.state in setOf("Pairing", "Discovering")) {
                    window.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                }
                onDispose { window.clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
            }

            val lifecycleOwner = LocalLifecycleOwner.current
            DisposableEffect(lifecycleOwner) {
                val observer = LifecycleEventObserver { _, event ->
                    if (event == Lifecycle.Event.ON_START) {
                        activityVisible = true
                        openedPairingWindow = false
                    }
                    if (event == Lifecycle.Event.ON_STOP) activityVisible = false
                }
                lifecycleOwner.lifecycle.addObserver(observer)
                onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
            }

            val context = LocalContext.current
            val coroutineScope = rememberCoroutineScope()

            // Clipboard listener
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

            // Polling snapshot
            LaunchedEffect(Unit) {
                while (isActive) {
                    runCatching { withContext(Dispatchers.IO) { Snapshot.parse(app.snapshot()) } }
                        .onSuccess { snapshot = it; error = null }
                        .onFailure { error = it.message ?: "Unable to read device state" }
                    delay(900)
                }
            }

            // Auto-discover when unpaired
            LaunchedEffect(activityVisible, snapshot?.state) {
                if (activityVisible && snapshot?.state == "Unpaired" && !openedPairingWindow) {
                    openedPairingWindow = true
                    runCatching { withContext(Dispatchers.IO) { app.command("""{"action":"discover"}""") } }
                        .onFailure { error = it.message ?: "Could not start nearby pairing" }
                }
            }

            CrossDeckTheme(
                context = context,
                themeMode = themeMode,
                selectedAccentHex = selectedAccentHex
            ) {
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    Box {
                        if (!solid && themeMode != ThemeMode.AMOLED) {
                            Box(
                                Modifier
                                    .align(Alignment.TopEnd)
                                    .size(240.dp)
                                    .blur(64.dp)
                                    .background(
                                        Brush.radialGradient(
                                            listOf(
                                                MaterialTheme.colorScheme.primary.copy(alpha = 0.20f),
                                                Color.Transparent
                                            )
                                        )
                                    )
                            )
                        }

                        Scaffold(
                            containerColor = Color.Transparent,
                            topBar = {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .statusBarsPadding()
                                        .padding(horizontal = 20.dp, vertical = 8.dp),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Text(
                                        text = "CrossDeck",
                                        style = MaterialTheme.typography.titleMedium,
                                        fontWeight = FontWeight.Bold,
                                        color = MaterialTheme.colorScheme.primary
                                    )
                                    ConnectionPill(
                                        state = snapshot?.state ?: "Unpaired",
                                        peerName = snapshot?.devices?.firstOrNull { it.state == "Connected" }?.name
                                    )
                                }
                            },
                            bottomBar = {
                                NavigationBar(
                                    containerColor = MaterialTheme.colorScheme.surface.copy(alpha = 0.92f),
                                    tonalElevation = 8.dp
                                ) {
                                    val navItems = listOf(
                                        Triple("Link", "⌂", 0),
                                        Triple("Clipboard", "📋", 1),
                                        Triple("Files", "📁", 2),
                                        Triple("Devices", "📱", 3),
                                        Triple("Deck", "▦", 4),
                                        Triple("Settings", "⚙", 5)
                                    )
                                    navItems.forEach { (label, iconGlyph, index) ->
                                        NavigationBarItem(
                                            selected = tab == index,
                                            onClick = { tab = index },
                                            icon = { Text(iconGlyph, fontSize = 20.sp) },
                                            label = { Text(label, style = MaterialTheme.typography.labelSmall) }
                                        )
                                    }
                                }
                            }
                        ) { padding ->
                            when (tab) {
                                0 -> LinkScreen(snapshot, error, app, onNavigate = { tab = it }, Modifier.padding(padding))
                                1 -> ClipboardScreen(snapshot, app, Modifier.padding(padding))
                                2 -> FilesScreen(
                                    snapshot = snapshot,
                                    app = app,
                                    incomingSharedPaths = pendingSharedPaths,
                                    onConsumeSharedPaths = { pendingSharedPaths = null },
                                    modifier = Modifier.padding(padding)
                                )
                                3 -> DevicesScreen(snapshot, error, app, Modifier.padding(padding))
                                4 -> DeckScreen(Modifier.padding(padding))
                                5 -> SettingsScreen(
                                    app = app,
                                    themeMode = themeMode,
                                    onThemeModeChange = { themeMode = it },
                                    selectedAccentHex = selectedAccentHex,
                                    onAccentChange = { selectedAccentHex = it },
                                    solid = solid,
                                    onSolidChange = { solid = it },
                                    modifier = Modifier.padding(padding)
                                )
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
            val app = application as CrossDeckApplication
            lifecycleScope.launch(Dispatchers.IO) {
                runCatching { app.clipboardSendText(text) }
            }
        }
        handleIncomingShare(intent)
    }
}

// SCREEN 1: LINK DASHBOARD
@Composable
private fun LinkScreen(
    snapshot: Snapshot?,
    error: String?,
    app: CrossDeckApplication,
    onNavigate: (Int) -> Unit,
    modifier: Modifier = Modifier
) {
    val metrics = LocalMetrics.current
    val connectedDevice = snapshot?.devices?.firstOrNull { it.state == "Connected" && it.trusted }

    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = metrics.large, vertical = metrics.medium),
        verticalArrangement = Arrangement.spacedBy(metrics.medium)
    ) {
        item {
            OneUiHeader(
                kicker = "CrossDeck Link",
                title = "Command Center",
                subtitle = "Manage cross-device links and real-time synchronization on your LAN."
            )
        }

        if (error != null) {
            item {
                Surface(
                    color = MaterialTheme.colorScheme.error.copy(alpha = 0.12f),
                    shape = RoundedCornerShape(metrics.cardRadius),
                    border = androidx.compose.foundation.BorderStroke(1.dp, MaterialTheme.colorScheme.error.copy(alpha = 0.3f)),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = error,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(metrics.medium)
                    )
                }
            }
        }

        // Live tiles grid
        item {
            LiveTileCard(
                kicker = "M2 · Active",
                title = "Clipboard Synchronization",
                status = "Bidirectional text, links, images with loop detection",
                iconGlyph = "📋",
                badgeText = "Live",
                onClick = { onNavigate(1) }
            )
        }

        item {
            LiveTileCard(
                kicker = "M1 · Active",
                title = "Device Management",
                status = if (connectedDevice != null) "Connected to ${connectedDevice.name}" else "Tap to pair or connect PC",
                iconGlyph = "📱",
                badgeText = if (connectedDevice != null) "Online" else "Ready",
                onClick = { onNavigate(3) }
            )
        }

        item {
            LiveTileCard(
                kicker = "M3 · Active",
                title = "File Transfer & Staging",
                status = "Fast chunked streaming with automatic resume",
                iconGlyph = "📁",
                badgeText = "Live",
                onClick = { onNavigate(2) }
            )
        }

        item {
            LiveTileCard(
                kicker = "M4 · Specification",
                title = "Phone Browser & Drop Edge",
                status = "Virtual filesystem and lazy transfer zone",
                iconGlyph = "🌐",
                badgeText = "M4",
                onClick = { onNavigate(4) }
            )
        }

        item {
            LiveTileCard(
                kicker = "M6 · Specification",
                title = "Low-Latency Screen Mirror",
                status = "1080p60 under 80 ms with touch injection",
                iconGlyph = "📺",
                badgeText = "M6",
                onClick = { onNavigate(4) }
            )
        }

        item {
            LiveTileCard(
                kicker = "M5 · Specification",
                title = "Smart Proximity Lock",
                status = "Walk-away detection and notification relays",
                iconGlyph = "🔒",
                badgeText = "M5",
                onClick = { onNavigate(4) }
            )
        }
    }
}

// SCREEN 2: CLIPBOARD MANAGER (M2)
@Composable
private fun ClipboardScreen(
    snapshot: Snapshot?,
    app: CrossDeckApplication,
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
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = metrics.large, vertical = metrics.medium),
        verticalArrangement = Arrangement.spacedBy(metrics.medium)
    ) {
        item {
            OneUiHeader(
                kicker = "Milestone 2",
                title = "Live Clipboard",
                subtitle = "Encrypted local clipboard history synchronized across devices."
            )
        }

        // Privacy banner
        item {
            Surface(
                color = MaterialTheme.colorScheme.primary.copy(alpha = 0.08f),
                shape = RoundedCornerShape(metrics.cardRadius),
                border = androidx.compose.foundation.BorderStroke(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.2f)),
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    modifier = Modifier.padding(metrics.medium),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(metrics.small)
                ) {
                    Text("🛡️", style = MaterialTheme.typography.titleMedium)
                    Text(
                        text = "Credit card Luhn validation and OS privacy flags active. Confidential clips are excluded.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
        }

        // Quick send text card
        item {
            CrossDeckCard {
                Text(
                    text = "Quick Send",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold
                )
                Spacer(Modifier.height(8.dp))
                OutlinedTextField(
                    value = sendText,
                    onValueChange = { sendText = it },
                    placeholder = { Text("Type text to send to PC…") },
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth(),
                    maxLines = 3
                )
                Spacer(Modifier.height(10.dp))
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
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
                        enabled = sendText.isNotBlank(),
                        shape = RoundedCornerShape(12.dp)
                    ) {
                        Text("Send to PC")
                    }
                }
            }
        }

        // Search & Filters
        item {
            Column(verticalArrangement = Arrangement.spacedBy(metrics.small)) {
                SearchField(
                    value = searchQuery,
                    onValueChange = { searchQuery = it },
                    placeholder = "Search clipboard history…"
                )

                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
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
                        label = { Text("Links") }
                    )
                    FilterChip(
                        selected = pinnedOnly,
                        onClick = { pinnedOnly = !pinnedOnly },
                        label = { Text("📌 Pinned") }
                    )
                }
            }
        }

        if (clipList.isEmpty()) {
            item {
                EmptyStateView(
                    glyph = "📋",
                    title = "No clips in history",
                    description = if (searchQuery.isNotEmpty()) "No items match your search." else "Copy anything on this phone or your PC to sync instantly."
                )
            }
        }

        items(clipList, key = { it.id }) { item ->
            CrossDeckCard {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Surface(
                        color = MaterialTheme.colorScheme.primary.copy(alpha = 0.12f),
                        shape = RoundedCornerShape(8.dp)
                    ) {
                        Text(
                            text = item.kind.uppercase(),
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp)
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
                            modifier = Modifier.size(36.dp)
                        ) {
                            Text(if (item.pinned) "📌" else "📍", fontSize = 16.sp)
                        }

                        IconButton(
                            onClick = {
                                scope.launch(Dispatchers.IO) {
                                    runCatching {
                                        val json = app.clipboardGet(item.id)
                                        val root = JSONObject(json)
                                        val payload = root.optJSONObject("payload")
                                        val textToCopy = when {
                                            payload?.has("Text") == true -> payload.getString("Text")
                                            payload?.has("Link") == true -> payload.getString("Link")
                                            payload?.has("Html") == true -> {
                                                val h = payload.optJSONObject("Html")
                                                h?.optString("plain_text")?.takeIf { it.isNotBlank() } ?: h?.optString("html")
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
                            modifier = Modifier.size(36.dp)
                        ) {
                            Text(if (copiedId == item.id) "✓" else "📋", fontSize = 16.sp)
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
                            modifier = Modifier.size(36.dp)
                        ) {
                            Text("✕", fontSize = 14.sp, color = MaterialTheme.colorScheme.error)
                        }
                    }
                }

                Spacer(Modifier.height(8.dp))
                Text(
                    text = item.preview,
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = 4
                )
            }
        }
    }
}

// SCREEN 3: DEVICES & PAIRING (M1)
@Composable
private fun DevicesScreen(
    snapshot: Snapshot?,
    loadError: String?,
    app: CrossDeckApplication,
    modifier: Modifier = Modifier
) {
    var busy by remember { mutableStateOf(false) }
    var failure by remember { mutableStateOf<String?>(null) }
    var revoking by remember { mutableStateOf<Device?>(null) }
    var renameOpen by remember { mutableStateOf(false) }
    var newName by remember(snapshot?.name) { mutableStateOf(snapshot?.name.orEmpty()) }
    val context = LocalContext.current
    val metrics = LocalMetrics.current

    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = metrics.large, vertical = metrics.medium),
        verticalArrangement = Arrangement.spacedBy(metrics.medium)
    ) {
        item {
            OneUiHeader(
                kicker = "Milestone 1",
                title = "Device Pairing",
                subtitle = "Bilateral verification code. Connect once, reconnects automatically."
            )
        }

        if (snapshot != null) {
            item {
                CrossDeckCard {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column {
                            Text("This Phone", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Text(snapshot.name, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                        }
                        TextButton(onClick = { newName = snapshot.name; renameOpen = true }) {
                            Text("Rename")
                        }
                    }
                }
            }
        }

        // Scan nearby button
        item {
            Button(
                enabled = !busy,
                onClick = {
                    busy = true
                    failure = null
                    (context as ComponentActivity).lifecycleScope.launch {
                        runCatching {
                            withContext(Dispatchers.IO) { app.command("""{"action":"discover"}""") }
                        }.onFailure { failure = it.message }.also { busy = false }
                    }
                },
                shape = RoundedCornerShape(14.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .height(52.dp)
            ) {
                Text(if (busy) "Searching nearby subnet…" else "Find a Device")
            }
        }

        // Active pairing card
        if (snapshot?.pairing != null) {
            val p = snapshot.pairing
            item {
                Surface(
                    color = MaterialTheme.colorScheme.surface,
                    shape = RoundedCornerShape(metrics.cardRadius),
                    border = androidx.compose.foundation.BorderStroke(2.dp, MaterialTheme.colorScheme.primary),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(
                        modifier = Modifier.padding(metrics.large),
                        verticalArrangement = Arrangement.spacedBy(metrics.small * 2)
                    ) {
                        Text("Verify This Device", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                        Text("Pairing with ${p.name}. Both screens must display the exact same code:", color = MaterialTheme.colorScheme.onSurfaceVariant)
                        Text(
                            text = p.code,
                            style = MaterialTheme.typography.displayMedium,
                            fontWeight = FontWeight.Bold,
                            color = MaterialTheme.colorScheme.primary,
                            letterSpacing = 6.sp
                        )
                        Text("Expires in ${p.seconds}s${if (p.confirmed) " · confirmed on this phone" else " · waiting for your confirmation"}", color = MaterialTheme.colorScheme.onSurfaceVariant)

                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            Button(
                                enabled = !p.confirmed,
                                onClick = {
                                    (context as ComponentActivity).lifecycleScope.launch {
                                        runCatching {
                                            withContext(Dispatchers.IO) {
                                                app.command(JSONObject().put("action", "confirm").put("id", p.id).toString())
                                            }
                                        }.onFailure { failure = it.message }
                                    }
                                },
                                shape = RoundedCornerShape(12.dp),
                                modifier = Modifier.weight(1f)
                            ) {
                                Text("Codes Match")
                            }
                            OutlinedButton(
                                onClick = {
                                    (context as ComponentActivity).lifecycleScope.launch {
                                        runCatching {
                                            withContext(Dispatchers.IO) {
                                                app.command(JSONObject().put("action", "reject").put("id", p.id).toString())
                                            }
                                        }.onFailure { failure = it.message }
                                    }
                                },
                                shape = RoundedCornerShape(12.dp)
                            ) {
                                Text("Reject")
                            }
                        }
                    }
                }
            }
        }

        val devices = snapshot?.devices.orEmpty()
        if (snapshot != null && devices.isEmpty()) {
            item {
                EmptyStateView(
                    glyph = "📱",
                    title = "No trusted devices yet",
                    description = "Keep CrossDeck open on your PC and tap Find a Device to pair."
                )
            }
        }

        items(devices, key = { it.id }) { d ->
            CrossDeckCard {
                Text(d.name, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                Text("${d.state.humanize()} · ${d.address.ifBlank { "LAN" }}", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(4.dp))
                if (d.trusted) {
                    TextButton(onClick = { revoking = d }) {
                        Text("Revoke trust", color = MaterialTheme.colorScheme.error)
                    }
                } else {
                    Button(
                        enabled = !busy,
                        onClick = {
                            busy = true
                            failure = null
                            (context as ComponentActivity).lifecycleScope.launch {
                                runCatching {
                                    withContext(Dispatchers.IO) {
                                        app.command(JSONObject().put("action", "pair").put("id", d.id).toString())
                                    }
                                }.onFailure { failure = it.message }.also { busy = false }
                            }
                        },
                        shape = RoundedCornerShape(10.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text("Pair with ${d.name}")
                    }
                }
            }
        }
    }

    revoking?.let { device ->
        AlertDialog(
            onDismissRequest = { revoking = null },
            title = { Text("Revoke ${device.name}?") },
            text = { Text("Removes bilateral trust. You will need to pair again to reconnect.") },
            confirmButton = {
                TextButton(onClick = {
                    revoking = null
                    (context as ComponentActivity).lifecycleScope.launch {
                        runCatching {
                            withContext(Dispatchers.IO) {
                                app.command(JSONObject().put("action", "revoke").put("id", device.id).toString())
                            }
                        }.onFailure { failure = it.message }
                    }
                }) { Text("Revoke", color = MaterialTheme.colorScheme.error) }
            },
            dismissButton = { TextButton(onClick = { revoking = null }) { Text("Cancel") } }
        )
    }

    if (renameOpen) {
        AlertDialog(
            onDismissRequest = { renameOpen = false },
            title = { Text("Rename Phone") },
            text = {
                OutlinedTextField(
                    value = newName,
                    onValueChange = { if (it.length <= 64) newName = it },
                    label = { Text("Device name") },
                    singleLine = true
                )
            },
            confirmButton = {
                TextButton(
                    enabled = newName.isNotBlank(),
                    onClick = {
                        (context as ComponentActivity).lifecycleScope.launch {
                            runCatching {
                                withContext(Dispatchers.IO) {
                                    app.command(JSONObject().put("action", "rename").put("name", newName).toString())
                                }
                            }.onSuccess { renameOpen = false }.onFailure { failure = it.message }
                        }
                    }
                ) { Text("Save") }
            },
            dismissButton = { TextButton(onClick = { renameOpen = false }) { Text("Cancel") } }
        )
    }
}

// SCREEN 4: DECK SCAFFOLD
@Composable
private fun DeckScreen(modifier: Modifier = Modifier) {
    val metrics = LocalMetrics.current
    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = metrics.large, vertical = metrics.medium),
        verticalArrangement = Arrangement.spacedBy(metrics.medium)
    ) {
        item {
            OneUiHeader(
                kicker = "Macro Pad",
                title = "Deck Foundation",
                subtitle = "Programmable tactile action pads for desktop automation."
            )
        }

        item {
            CrossDeckCard {
                Text("Tactile Action Grid", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                Spacer(Modifier.height(8.dp))
                Text("Tap any macro key to test the tactile responsive spring behavior.", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(16.dp))

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    listOf("Paste #1", "Play/Pause", "Mute PC", "Lock PC").forEach { label ->
                        Surface(
                            color = MaterialTheme.colorScheme.surfaceVariant,
                            shape = RoundedCornerShape(14.dp),
                            modifier = Modifier
                                .weight(1f)
                                .height(80.dp)
                                .clickable { }
                        ) {
                            Box(contentAlignment = Alignment.Center, modifier = Modifier.padding(6.dp)) {
                                Text(label, style = MaterialTheme.typography.labelSmall, fontWeight = FontWeight.Bold)
                            }
                        }
                    }
                }
            }
        }
    }
}

// SCREEN 5: SETTINGS
@Composable
private fun SettingsScreen(
    app: CrossDeckApplication,
    themeMode: ThemeMode,
    onThemeModeChange: (ThemeMode) -> Unit,
    selectedAccentHex: String,
    onAccentChange: (String) -> Unit,
    solid: Boolean,
    onSolidChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    val context = LocalContext.current
    val metrics = LocalMetrics.current
    var nearbyStatus by remember { mutableStateOf(app.nearbyStatus()) }
    val notificationManager = remember { context.getSystemService(NotificationManager::class.java) }
    var notificationPermissionGranted by remember {
        mutableStateOf(Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || context.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) == android.content.pm.PackageManager.PERMISSION_GRANTED)
    }
    var notificationsEnabled by remember {
        mutableStateOf(notificationManager.areNotificationsEnabled() && notificationPermissionGranted)
    }

    val nearbyPermissions = remember {
        arrayOf(android.Manifest.permission.BLUETOOTH_SCAN, android.Manifest.permission.BLUETOOTH_ADVERTISE, android.Manifest.permission.BLUETOOTH_CONNECT)
    }
    val nearbyPermissionRequest = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { result ->
        if (result.values.all { it }) {
            context.startForegroundService(Intent(context, ConnectionService::class.java).setAction(ConnectionService.ACTION_REFRESH_NEARBY))
        } else {
            app.setNearbyStatus("Nearby device permission was not granted")
        }
    }

    LaunchedEffect(app) {
        while (isActive) {
            nearbyStatus = app.nearbyStatus()
            notificationPermissionGranted = Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || context.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) == android.content.pm.PackageManager.PERMISSION_GRANTED
            notificationsEnabled = notificationManager.areNotificationsEnabled() && notificationPermissionGranted
            delay(1000)
        }
    }

    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = metrics.large, vertical = metrics.medium),
        verticalArrangement = Arrangement.spacedBy(metrics.medium)
    ) {
        item {
            OneUiHeader(
                kicker = "Preferences",
                title = "Settings",
                subtitle = "Themes, accents, permissions and background execution."
            )
        }

        // Appearance
        item {
            CrossDeckCard {
                Text("Appearance", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                Spacer(Modifier.height(12.dp))

                Text("Theme Mode", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    listOf(
                        ThemeMode.SYSTEM to "System",
                        ThemeMode.LIGHT to "Light",
                        ThemeMode.DARK to "Dark",
                        ThemeMode.AMOLED to "AMOLED"
                    ).forEach { (mode, label) ->
                        FilterChip(
                            selected = themeMode == mode,
                            onClick = { onThemeModeChange(mode) },
                            label = { Text(label, style = MaterialTheme.typography.labelSmall) }
                        )
                    }
                }

                Spacer(Modifier.height(16.dp))
                Text("Accent Palette", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(6.dp))
                AccentSelector(
                    selectedHex = selectedAccentHex,
                    onSelectHex = onAccentChange
                )

                Spacer(Modifier.height(12.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column {
                        Text("Solid Surfaces", style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold)
                        Text("Disable decorative transparency", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    Switch(checked = solid, onCheckedChange = onSolidChange)
                }
            }
        }

        // System Permissions
        item {
            CrossDeckCard {
                Text("Permissions & Background Service", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                Spacer(Modifier.height(8.dp))
                Text(
                    "CrossDeck requires foreground service and notifications to maintain background synchronization.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
                Spacer(Modifier.height(12.dp))

                OutlinedButton(
                    onClick = {
                        val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
                        try { context.startActivity(intent) }
                        catch (_: ActivityNotFoundException) {
                            context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:${context.packageName}".toUri()))
                        }
                    },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(if (notificationsEnabled) "Notification Settings (Enabled)" else "Grant Notification Permission")
                }

                Spacer(Modifier.height(8.dp))
                OutlinedButton(
                    onClick = { context.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)) },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("Review Battery Restrictions")
                }

                Spacer(Modifier.height(8.dp))
                OutlinedButton(
                    onClick = {
                        if (nearbyPermissions.all { context.checkSelfPermission(it) == android.content.pm.PackageManager.PERMISSION_GRANTED }) {
                            context.startForegroundService(Intent(context, ConnectionService::class.java).setAction(ConnectionService.ACTION_REFRESH_NEARBY))
                        } else {
                            nearbyPermissionRequest.launch(nearbyPermissions)
                        }
                    },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(if (nearbyStatus == "Nearby discovery active") "Refresh Nearby Discovery" else "Enable Bluetooth Nearby Discovery")
                }
            }
        }
    }
}

private data class TransferHistoryItem(
    val transferId: String,
    val direction: String,
    val state: String,
    val title: String,
    val totalBytes: Long,
    val totalFiles: Int,
    val createdAt: Long,
    val savePath: String?
) {
    companion object {
        fun parseList(json: String): List<TransferHistoryItem> {
            val list = mutableListOf<TransferHistoryItem>()
            val array = JSONArray(json)
            for (i in 0 until array.length()) {
                val obj = array.getJSONObject(i)
                list.add(
                    TransferHistoryItem(
                        transferId = obj.getString("transfer_id"),
                        direction = obj.getString("direction"),
                        state = obj.getString("state"),
                        title = obj.optString("title", "File Transfer"),
                        totalBytes = obj.optLong("total_bytes", 0L),
                        totalFiles = obj.optInt("total_files", 1),
                        createdAt = obj.optLong("created_at", 0L),
                        savePath = obj.optString("save_path").takeIf { it.isNotEmpty() }
                    )
                )
            }
            return list
        }
    }
}

private fun queryFileName(context: Context, uri: android.net.Uri): String? {
    if (uri.scheme == "content") {
        context.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                val idx = cursor.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME)
                if (idx != -1) return cursor.getString(idx)
            }
        }
    }
    return uri.lastPathSegment
}

private fun formatBytes(bytes: Long): String {
    if (bytes < 1024) return "$bytes B"
    val kb = bytes / 1024.0
    if (kb < 1024) return String.format(java.util.Locale.US, "%.1f KB", kb)
    val mb = kb / 1024.0
    if (mb < 1024) return String.format(java.util.Locale.US, "%.1f MB", mb)
    val gb = mb / 1024.0
    return String.format(java.util.Locale.US, "%.2f GB", gb)
}

private fun formatSpeed(bps: Long): String {
    val mBps = bps / (1024.0 * 1024.0)
    return if (mBps >= 1.0) {
        String.format(java.util.Locale.US, "%.1f MB/s", mBps)
    } else {
        val kBps = bps / 1024.0
        String.format(java.util.Locale.US, "%.1f KB/s", kBps)
    }
}

// SCREEN: FILES & TRANSFERS (M3)
@Composable
private fun FilesScreen(
    snapshot: Snapshot?,
    app: CrossDeckApplication,
    incomingSharedPaths: List<String>?,
    onConsumeSharedPaths: () -> Unit,
    modifier: Modifier = Modifier
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val metrics = LocalMetrics.current
    val connectedDevice = snapshot?.devices?.firstOrNull { it.state == "Connected" && it.trusted }

    var activeTransferId by remember { mutableStateOf<String?>(null) }
    var activeProgress by remember { mutableStateOf<uniffi.platform_android_bridge.BridgeTransferProgress?>(null) }
    var historyItems by remember { mutableStateOf<List<TransferHistoryItem>>(emptyList()) }
    var priority by remember { mutableStateOf("normal") }
    val downloadDir = remember { app.transferGetDownloadDir() }

    fun refreshHistory() {
        scope.launch(Dispatchers.IO) {
            runCatching {
                val json = app.transferList(50)
                val list = TransferHistoryItem.parseList(json)
                withContext(Dispatchers.Main) {
                    historyItems = list
                    if (activeTransferId == null) {
                        val active = list.firstOrNull { it.state == "in_progress" || it.state == "paused" || it.state == "pending" }
                        if (active != null) activeTransferId = active.transferId
                    }
                }
            }
        }
    }

    LaunchedEffect(activeTransferId) {
        while (isActive) {
            val tid = activeTransferId
            if (tid != null) {
                withContext(Dispatchers.IO) {
                    val prog = app.transferGetProgress(tid)
                    withContext(Dispatchers.Main) {
                        activeProgress = prog
                        if (prog == null || prog.state == "completed" || prog.state == "failed" || prog.state == "cancelled") {
                            refreshHistory()
                        }
                    }
                }
            } else {
                refreshHistory()
            }
            delay(500)
        }
    }

    // Handle incoming shared files from share sheet
    LaunchedEffect(incomingSharedPaths, connectedDevice) {
        if (!incomingSharedPaths.isNullOrEmpty() && connectedDevice != null) {
            val paths = incomingSharedPaths
            onConsumeSharedPaths()
            scope.launch(Dispatchers.IO) {
                runCatching {
                    val tid = app.transferSendFiles(connectedDevice.id, paths, priority)
                    withContext(Dispatchers.Main) {
                        activeTransferId = tid
                        Toast.makeText(context, "Sending ${paths.size} file(s) to ${connectedDevice.name}", Toast.LENGTH_SHORT).show()
                    }
                }.onFailure {
                    withContext(Dispatchers.Main) {
                        Toast.makeText(context, "Transfer failed: ${it.message}", Toast.LENGTH_LONG).show()
                    }
                }
            }
        }
    }

    val filePicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenMultipleDocuments()
    ) { uris ->
        if (uris.isNotEmpty() && connectedDevice != null) {
            scope.launch(Dispatchers.IO) {
                val stagingDir = java.io.File(context.cacheDir, "transfer_staging").apply { mkdirs() }
                val paths = uris.mapNotNull { uri ->
                    runCatching {
                        val name = queryFileName(context, uri) ?: "upload_${System.currentTimeMillis()}"
                        val target = java.io.File(stagingDir, name)
                        context.contentResolver.openInputStream(uri)?.use { input ->
                            target.outputStream().use { output -> input.copyTo(output) }
                        }
                        target.absolutePath
                    }.getOrNull()
                }
                if (paths.isNotEmpty()) {
                    runCatching {
                        val tid = app.transferSendFiles(connectedDevice.id, paths, priority)
                        withContext(Dispatchers.Main) {
                            activeTransferId = tid
                            Toast.makeText(context, "Sending ${paths.size} file(s)...", Toast.LENGTH_SHORT).show()
                        }
                    }.onFailure {
                        withContext(Dispatchers.Main) {
                            Toast.makeText(context, "Send failed: ${it.message}", Toast.LENGTH_LONG).show()
                        }
                    }
                }
            }
        }
    }

    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = metrics.large, vertical = metrics.medium),
        verticalArrangement = Arrangement.spacedBy(metrics.medium)
    ) {
        item {
            OneUiHeader(
                kicker = "Milestone 3",
                title = "File Transfer",
                subtitle = "High-speed peer-to-peer file transfer with auto-resume and cryptographic verification."
            )
        }

        // Active Transfer Banner / Progress
        val prog = activeProgress
        if (prog != null && prog.state in setOf("in_progress", "pending", "paused")) {
            item {
                Surface(
                    color = MaterialTheme.colorScheme.surface,
                    shape = RoundedCornerShape(20.dp),
                    border = androidx.compose.foundation.BorderStroke(1.5.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.5f)),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Column(Modifier.padding(16.dp)) {
                        Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Surface(
                                color = MaterialTheme.colorScheme.primary.copy(alpha = 0.15f),
                                shape = RoundedCornerShape(8.dp)
                            ) {
                                Text(
                                    text = prog.direction.uppercase(),
                                    style = MaterialTheme.typography.labelSmall,
                                    fontWeight = FontWeight.Bold,
                                    color = MaterialTheme.colorScheme.primary,
                                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp)
                                )
                            }
                            Text(
                                text = when (prog.state) {
                                    "paused" -> "Paused"
                                    "in_progress" -> formatSpeed(prog.speedBps.toLong())
                                    else -> prog.state
                                },
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = FontWeight.Bold,
                                color = if (prog.state == "paused") MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary
                            )
                        }

                        Spacer(Modifier.height(8.dp))
                        Text(
                            text = prog.title,
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.Bold
                        )
                        if (!prog.currentFile.isNullOrEmpty()) {
                            Text(
                                text = prog.currentFile!!,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant
                            )
                        }

                        Spacer(Modifier.height(12.dp))
                        val progressFraction = if (prog.totalBytes > 0UL) {
                            (prog.bytesTransferred.toFloat() / prog.totalBytes.toFloat()).coerceIn(0f, 1f)
                        } else 0f
                        LinearProgressIndicator(
                            progress = { progressFraction },
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(8.dp)
                                .clip(RoundedCornerShape(4.dp))
                        )

                        Spacer(Modifier.height(8.dp))
                        Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween
                        ) {
                            Text(
                                text = "${formatBytes(prog.bytesTransferred.toLong())} / ${formatBytes(prog.totalBytes.toLong())}",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant
                            )
                            if (prog.etaSeconds != null && prog.etaSeconds!! > 0UL) {
                                Text(
                                    text = "ETA: ${prog.etaSeconds}s",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant
                                )
                            }
                        }

                        Spacer(Modifier.height(12.dp))
                        Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            if (prog.state == "in_progress") {
                                OutlinedButton(
                                    onClick = {
                                        scope.launch(Dispatchers.IO) {
                                            runCatching { app.transferPause(prog.transferId) }
                                        }
                                    },
                                    modifier = Modifier.weight(1f)
                                ) {
                                    Text("Pause")
                                }
                            } else if (prog.state == "paused") {
                                Button(
                                    onClick = {
                                        scope.launch(Dispatchers.IO) {
                                            runCatching { app.transferResume(prog.transferId) }
                                        }
                                    },
                                    modifier = Modifier.weight(1f)
                                ) {
                                    Text("Resume")
                                }
                            }
                            OutlinedButton(
                                onClick = {
                                    scope.launch(Dispatchers.IO) {
                                        runCatching { app.transferCancel(prog.transferId, "Cancelled by user") }
                                    }
                                },
                                colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.error),
                                modifier = Modifier.weight(1f)
                            ) {
                                Text("Cancel")
                            }
                        }
                    }
                }
            }
        }

        // Send Files Card
        item {
            CrossDeckCard {
                Text(
                    text = "Send Files & Folders",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    text = if (connectedDevice != null) "Send directly to ${connectedDevice.name} over encrypted local QUIC link."
                    else "Connect to your PC to send files directly.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )

                Spacer(Modifier.height(12.dp))
                Row(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text("Priority:", style = MaterialTheme.typography.labelSmall)
                    listOf("low", "normal", "high").forEach { p ->
                        Surface(
                            color = if (priority == p) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceVariant,
                            shape = RoundedCornerShape(8.dp),
                            modifier = Modifier.clickable { priority = p }
                        ) {
                            Text(
                                text = p.replaceFirstChar { it.uppercase() },
                                style = MaterialTheme.typography.labelSmall,
                                color = if (priority == p) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp)
                            )
                        }
                    }
                }

                Spacer(Modifier.height(12.dp))
                Button(
                    onClick = { filePicker.launch(arrayOf("*/*")) },
                    enabled = connectedDevice != null,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(if (connectedDevice != null) "Choose Files to Send" else "Connect PC to Send Files")
                }
            }
        }

        // Storage Directory
        item {
            CrossDeckCard {
                Row(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Download Directory", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        Text(downloadDir, style = MaterialTheme.typography.bodySmall, maxLines = 1)
                    }
                }
            }
        }

        // Transfer History
        item {
            Text(
                text = "Transfer History",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.padding(top = 8.dp)
            )
        }

        if (historyItems.isEmpty()) {
            item {
                Surface(
                    color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.5f),
                    shape = RoundedCornerShape(16.dp),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = "No transfers recorded yet.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(16.dp)
                    )
                }
            }
        } else {
            items(historyItems, key = { it.transferId }) { item ->
                Surface(
                    color = MaterialTheme.colorScheme.surface,
                    shape = RoundedCornerShape(16.dp),
                    border = androidx.compose.foundation.BorderStroke(1.dp, MaterialTheme.colorScheme.outline),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(14.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Row(
                            Modifier.weight(1f),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp)
                        ) {
                            Text(
                                text = if (item.direction == "outgoing") "↑" else "↓",
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.Bold,
                                color = if (item.direction == "outgoing") MaterialTheme.colorScheme.primary else Color(0xFF10B981)
                            )
                            Column {
                                Text(
                                    text = item.title,
                                    style = MaterialTheme.typography.bodyMedium,
                                    fontWeight = FontWeight.SemiBold,
                                    maxLines = 1
                                )
                                Text(
                                    text = "${formatBytes(item.totalBytes)} · ${item.state.replaceFirstChar { it.uppercase() }}",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant
                                )
                            }
                        }

                        if (item.state == "completed" && !item.savePath.isNullOrEmpty()) {
                            TextButton(
                                onClick = {
                                    val file = java.io.File(item.savePath)
                                    if (file.exists()) {
                                        val uri = androidx.core.content.FileProvider.getUriForFile(
                                            context,
                                            "${context.packageName}.fileprovider",
                                            file
                                        )
                                        val viewIntent = Intent(Intent.ACTION_VIEW).apply {
                                            setDataAndType(uri, "*/*")
                                            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                                        }
                                        runCatching { context.startActivity(viewIntent) }
                                    }
                                }
                            ) {
                                Text("Open")
                            }
                        }
                    }
                }
            }
        }
    }
}
