package io.github.itisphoenix.crossdeck3

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.bluetooth.le.AdvertiseCallback
import android.bluetooth.le.AdvertiseData
import android.bluetooth.le.AdvertiseSettings
import android.bluetooth.le.BluetoothLeAdvertiser
import android.bluetooth.le.BluetoothLeScanner
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.Context
import android.content.BroadcastReceiver
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkRequest
import android.net.NetworkCapabilities
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.ParcelUuid
import android.os.SystemClock
import java.util.UUID
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.Executors
import java.util.concurrent.ConcurrentHashMap

class ConnectionService : Service() {
    private lateinit var connectivity: ConnectivityManager
    private var callback: ConnectivityManager.NetworkCallback? = null
    private var multicastLock: WifiManager.MulticastLock? = null
    private val worker = Executors.newSingleThreadExecutor()
    private val addresses = ConcurrentHashMap<Network, Set<java.net.InetAddress>>()
    private val networkStateLock = Any()
    private val wifiOrEthernet = mutableSetOf<Network>()
    private val announcedAddresses = mutableMapOf<Network, Set<java.net.InetAddress>>()
    private var advertiser: BluetoothLeAdvertiser? = null
    private var scanner: BluetoothLeScanner? = null
    private var advertising = false
    private var scanning = false
    private var nearbyError: String? = null
    private val lastNudge = AtomicLong(-5_000)
    private val serviceId = ParcelUuid(UUID.fromString("4a5eac10-6a93-4d4e-aac3-75b4569ab001"))
    private val bluetoothStateReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != BluetoothAdapter.ACTION_STATE_CHANGED) return
            val state = intent.getIntExtra(BluetoothAdapter.EXTRA_STATE, BluetoothAdapter.ERROR)
            execute {
                if (state == BluetoothAdapter.STATE_ON) startNearbyDiscovery()
                else {
                    stopNearbyDiscovery()
                    (application as CrossDeckApplication).setNearbyStatus(if (state == BluetoothAdapter.STATE_TURNING_ON) "Bluetooth is starting" else "Bluetooth is off")
                }
            }
        }
    }
    private val advertiseCallback = object : AdvertiseCallback() {
        override fun onStartSuccess(settingsInEffect: AdvertiseSettings) { advertising = true; updateNearbyStatus() }
        override fun onStartFailure(errorCode: Int) { advertising = false; nearbyError = "Bluetooth advertising unavailable ($errorCode)"; updateNearbyStatus() }
    }
    private val scanCallback = object : ScanCallback() {
        override fun onScanResult(callbackType: Int, result: ScanResult) = onGenericPeerSeen()
        override fun onBatchScanResults(results: MutableList<ScanResult>) { if (results.isNotEmpty()) onGenericPeerSeen() }
        override fun onScanFailed(errorCode: Int) { scanning = false; nearbyError = "Bluetooth scanning unavailable ($errorCode)"; updateNearbyStatus() }
    }

    @Volatile private var clipPolling = true

    override fun onCreate() {
        super.onCreate()
        createNotificationChannel()
        startForeground(71, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
        val bluetoothFilter = IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED)
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(bluetoothStateReceiver, bluetoothFilter, Context.RECEIVER_EXPORTED)
        else @Suppress("DEPRECATION") registerReceiver(bluetoothStateReceiver, bluetoothFilter)
        val wifi = applicationContext.getSystemService(WIFI_SERVICE) as? WifiManager
        multicastLock = wifi?.createMulticastLock("crossdeck-mdns")?.apply { setReferenceCounted(false); acquire() }
        connectivity = getSystemService(CONNECTIVITY_SERVICE) as ConnectivityManager
        callback = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) { execute { (application as CrossDeckApplication).networkChanged() } }
            override fun onLost(network: Network) {
                synchronized(networkStateLock) {
                    addresses.remove(network)
                    wifiOrEthernet.remove(network)
                    announcedAddresses.remove(network)
                }
                execute { (application as CrossDeckApplication).networkChanged() }
            }
            override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
                val readyTransport = capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
                    capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
                val available = synchronized(networkStateLock) {
                    if (readyTransport) wifiOrEthernet.add(network) else wifiOrEthernet.remove(network)
                    markNetworkAvailableIfReady(network)
                }
                if (available) execute { (application as CrossDeckApplication).networkAvailable() }
            }
            override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) {
                val current: Set<java.net.InetAddress> = properties.linkAddresses.mapNotNullTo(linkedSetOf()) {
                    it.address.takeIf { address -> address is java.net.Inet4Address }
                }
                val available = synchronized(networkStateLock) {
                    addresses[network] = current
                    markNetworkAvailableIfReady(network)
                }
                if (available) execute { (application as CrossDeckApplication).networkAvailable() }
            }
        }.also { connectivity.registerNetworkCallback(NetworkRequest.Builder().build(), it) }
        execute { runCatching { (application as CrossDeckApplication).client() }.onFailure {
            val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            manager.notify(71, Notification.Builder(this, "connection").setSmallIcon(android.R.drawable.stat_notify_error)
                .setContentTitle(applicationInfo.loadLabel(packageManager)).setContentText("Secure setup needs attention · open CrossDeck")
                .setContentIntent(PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE))
                .setOngoing(true).setCategory(Notification.CATEGORY_SERVICE).build())
        } }
        execute { startNearbyDiscovery() }
        kotlin.concurrent.thread(name = "crossdeck-clip-poller", isDaemon = true) { pollIncomingClipboard() }
    }

    private fun pollIncomingClipboard() {
        while (clipPolling) {
            try {
                val app = application as CrossDeckApplication
                var latest = app.clipboardPollLatest()
                var batchCount = 0
                while (latest != null && batchCount < 20) {
                    batchCount++
                    applyRemoteClipboard(latest)
                    latest = app.clipboardPollLatest()
                }
            } catch (_: Throwable) {}
            try {
                Thread.sleep(50)
            } catch (_: InterruptedException) {
                break
            }
        }
    }

    private fun applyRemoteClipboard(jsonStr: String) {
        val root = org.json.JSONObject(jsonStr)
        val payload = root.optJSONObject("payload") ?: return

        if (payload.has("Image")) {
            val img = payload.getJSONObject("Image")
            val mimeType = img.optString("mime_type", "image/png")
            val dataArr = img.optJSONArray("data")
            if (dataArr != null && dataArr.length() > 0) {
                val bytes = ByteArray(dataArr.length()) { i -> dataArr.getInt(i).toByte() }
                val ext = if (mimeType.contains("png")) "png" else if (mimeType.contains("jpeg") || mimeType.contains("jpg")) "jpg" else "bmp"
                val file = java.io.File(cacheDir, "remote_clip.$ext")
                file.writeBytes(bytes)
                android.util.Log.i("CrossDeckClip", "Applied remote image: size=${bytes.size} mime=$mimeType")
                lastAppliedText = file.absolutePath
                lastAppliedTime = System.currentTimeMillis()
                android.os.Handler(android.os.Looper.getMainLooper()).post {
                    runCatching {
                        val uri = androidx.core.content.FileProvider.getUriForFile(this, "$packageName.fileprovider", file)
                        val cb = getSystemService(Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
                        val clip = android.content.ClipData.newUri(contentResolver, "CrossDeck", uri)
                        cb.setPrimaryClip(clip)
                    }
                }
            }
            return
        }

        if (payload.has("Html")) {
            val h = payload.getJSONObject("Html")
            val html = h.optString("html")
            val plain = h.optString("plain_text").takeIf { it.isNotBlank() } ?: html
            android.util.Log.i("CrossDeckClip", "Applied remote html: length=${html.length}")
            lastAppliedText = plain
            lastAppliedTime = System.currentTimeMillis()
            android.os.Handler(android.os.Looper.getMainLooper()).post {
                runCatching {
                    val cb = getSystemService(Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
                    cb.setPrimaryClip(android.content.ClipData.newHtmlText("CrossDeck", plain, html))
                }
            }
            return
        }

        val textToCopy: String? = when {
            payload.has("Text") -> payload.getString("Text")
            payload.has("Link") -> payload.getString("Link")
            payload.has("type") -> when (payload.getString("type")) {
                "text", "link" -> payload.optString("data", payload.optString("content"))
                else -> null
            }
            else -> root.optString("preview").takeIf { it.isNotBlank() }
        }

        if (!textToCopy.isNullOrBlank()) {
            android.util.Log.i("CrossDeckClip", "Applied remote clip: length=${textToCopy.length}")
            lastAppliedText = textToCopy
            lastAppliedTime = System.currentTimeMillis()
            android.os.Handler(android.os.Looper.getMainLooper()).post {
                runCatching {
                    val cb = getSystemService(Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
                    cb.setPrimaryClip(android.content.ClipData.newPlainText("CrossDeck", textToCopy))
                }
            }
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_REFRESH_NEARBY -> execute { startNearbyDiscovery() }
            ACTION_SEND_CLIPBOARD -> execute {
                val text = intent.getStringExtra("text")
                if (!text.isNullOrBlank()) {
                    val app = application as CrossDeckApplication
                    android.util.Log.d("CrossDeckClip", "ACTION_SEND_CLIPBOARD length=${text.length}")
                    runCatching { app.clipboardSendText(text) }
                }
            }
            ACTION_SYNC_CLIPBOARD -> execute {
                val app = application as CrossDeckApplication
                val latest = app.clipboardPollLatest()
                if (latest != null) {
                    runCatching {
                        applyRemoteClipboard(latest)
                    }
                }
            }
        }
        return START_STICKY
    }
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        clipPolling = false
        runCatching { unregisterReceiver(bluetoothStateReceiver) }
        stopNearbyDiscovery()
        callback?.let { runCatching { connectivity.unregisterNetworkCallback(it) } }
        multicastLock?.let { if (it.isHeld) it.release() }
        (application as CrossDeckApplication).shutdown()
        super.onDestroy()
    }

    @SuppressLint("MissingPermission")
    private fun startNearbyDiscovery() {
        stopNearbyDiscovery()
        val app = application as CrossDeckApplication
        if (!hasNearbyPermissions()) { app.setNearbyStatus("Allow Nearby devices to enable optional discovery"); return }
        val adapter = getSystemService(BluetoothManager::class.java)?.adapter
        if (adapter == null) { app.setNearbyStatus("Bluetooth is unavailable on this device"); return }
        if (!adapter.isEnabled) { app.setNearbyStatus("Bluetooth is off"); return }
        val nextAdvertiser = adapter.bluetoothLeAdvertiser
        val nextScanner = adapter.bluetoothLeScanner
        if (nextAdvertiser == null || nextScanner == null) { app.setNearbyStatus("Bluetooth nearby discovery is unavailable"); return }
        advertiser = nextAdvertiser
        scanner = nextScanner
        nearbyError = null
        try {
            advertiser?.startAdvertising(
                AdvertiseSettings.Builder().setAdvertiseMode(AdvertiseSettings.ADVERTISE_MODE_LOW_POWER).setTxPowerLevel(AdvertiseSettings.ADVERTISE_TX_POWER_LOW).setConnectable(false).setTimeout(0).build(),
                AdvertiseData.Builder().addServiceUuid(serviceId).setIncludeDeviceName(false).build(),
                advertiseCallback)
            scanner?.startScan(listOf(ScanFilter.Builder().setServiceUuid(serviceId).build()), ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_POWER).build(), scanCallback)
            scanning = true
            updateNearbyStatus()
        } catch (_: SecurityException) {
            stopNearbyDiscovery()
            app.setNearbyStatus("Nearby device permission is needed")
        } catch (_: RuntimeException) {
            stopNearbyDiscovery()
            app.setNearbyStatus("Bluetooth nearby discovery could not start")
        }
    }

    @SuppressLint("MissingPermission")
    private fun stopNearbyDiscovery() {
        runCatching { scanner?.stopScan(scanCallback) }
        runCatching { advertiser?.stopAdvertising(advertiseCallback) }
        scanner = null
        advertiser = null
        scanning = false
        advertising = false
    }

    private fun hasNearbyPermissions() = listOf(
        android.Manifest.permission.BLUETOOTH_SCAN,
        android.Manifest.permission.BLUETOOTH_ADVERTISE,
        android.Manifest.permission.BLUETOOTH_CONNECT
    ).all { checkSelfPermission(it) == android.content.pm.PackageManager.PERMISSION_GRANTED }

    private fun updateNearbyStatus() {
        val status = nearbyError ?: if (advertising && scanning) "Nearby discovery active" else "Starting nearby discovery"
        (application as CrossDeckApplication).setNearbyStatus(status)
    }

    private fun onGenericPeerSeen() {
        val now = SystemClock.elapsedRealtime()
        while (true) {
            val previous = lastNudge.get()
            if (now - previous < 5_000) return
            if (lastNudge.compareAndSet(previous, now)) break
        }
        execute { (application as CrossDeckApplication).networkChanged() }
    }

    private fun execute(action: () -> Unit) { runCatching { worker.execute(action) } }

    private fun markNetworkAvailableIfReady(network: Network): Boolean {
        val current = addresses[network].orEmpty()
        if (network !in wifiOrEthernet || current.isEmpty()) {
            announcedAddresses.remove(network)
            return false
        }
        if (announcedAddresses[network] == current) return false
        announcedAddresses[network] = current
        return true
    }

    private fun createNotificationChannel() {
        (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).createNotificationChannel(
            NotificationChannel("connection", "Device connection", NotificationManager.IMPORTANCE_LOW).apply { description = "Keeps trusted-device discovery and reconnect active" })
    }

    private fun notification(): Notification {
        val syncIntent = Intent(this, ConnectionService::class.java).apply { action = ACTION_SYNC_CLIPBOARD }
        val syncPending = PendingIntent.getService(this, 1, syncIntent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val syncAction = Notification.Action.Builder(null, "Sync Clipboard", syncPending).build()
        return Notification.Builder(this, "connection")
            .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth)
            .setContentTitle(applicationInfo.loadLabel(packageManager))
            .setContentText("Keeping CrossDeck ready for trusted devices")
            .setContentIntent(PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE))
            .addAction(syncAction)
            .setOngoing(true).setCategory(Notification.CATEGORY_SERVICE).build()
    }

    companion object {
        const val ACTION_REFRESH_NEARBY = "io.github.itisphoenix.crossdeck3.REFRESH_NEARBY"
        const val ACTION_SYNC_CLIPBOARD = "io.github.itisphoenix.crossdeck3.SYNC_CLIPBOARD"
        const val ACTION_SEND_CLIPBOARD = "io.github.itisphoenix.crossdeck3.SEND_CLIPBOARD"
        @Volatile var lastAppliedText: String? = null
        @Volatile var lastAppliedTime: Long = 0L
    }
}
