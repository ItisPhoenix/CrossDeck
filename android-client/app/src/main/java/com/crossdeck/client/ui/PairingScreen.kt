package com.crossdeck.client.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import android.content.Intent
import android.view.HapticFeedbackConstants
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import com.crossdeck.client.QrScannerActivity
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.RepeatMode
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.alpha
import com.crossdeck.client.connection.PairingSecurity
import com.crossdeck.client.ui.theme.SignalCyan
import java.net.Inet4Address
import java.net.NetworkInterface

private fun isTailscaleIpv4(address: String): Boolean {
    val parts = address.trim().split('.')
    if (parts.size != 4) return false
    val first = parts[0].toIntOrNull() ?: return false
    val second = parts[1].toIntOrNull() ?: return false
    return first == 100 && (second in 64..127)
}

private fun detectLocalTailscaleIp(): String? {
    return runCatching {
        NetworkInterface.getNetworkInterfaces()?.toList().orEmpty()
            .asSequence()
            .filter { it.isUp && !it.isLoopback }
            .flatMap { it.inetAddresses.toList().asSequence() }
            .filterIsInstance<Inet4Address>()
            .mapNotNull { it.hostAddress }
            .firstOrNull { isTailscaleIpv4(it) }
    }.getOrNull()
}

@Composable
fun PairingScreen(
    connecting: Boolean,
    errorMessage: String?,
    defaultIp: String,
    defaultPort: String,
    defaultFingerprint: String,
    accentColorHex: String,
    onConnect: (ip: String, port: Int, pin: String, fingerprint: String) -> Unit,
    onScan: ((ip: String, port: Int, hostName: String, fingerprint: String) -> Unit) -> Unit
) {
    var ip by remember { mutableStateOf(defaultIp) }
    var port by remember { mutableStateOf(defaultPort) }
    var pin by remember { mutableStateOf("") }
    var fingerprint by remember { mutableStateOf(defaultFingerprint) }
    var fingerprintVerified by remember { mutableStateOf(false) }
    var showAdvancedIdentity by remember { mutableStateOf(false) }
    var scanning by remember { mutableStateOf(false) }
    var scanStatus by remember { mutableStateOf<String?>(null) }
    var tailscaleMode by remember { mutableStateOf(isTailscaleIpv4(defaultIp)) }
    var localTailscaleIp by remember { mutableStateOf<String?>(null) }
    var lanIpDraft by remember { mutableStateOf(if (isTailscaleIpv4(defaultIp)) "" else defaultIp) }
    var tailscaleIpDraft by remember { mutableStateOf(if (isTailscaleIpv4(defaultIp)) defaultIp else "") }

    val context = LocalContext.current
    val view = LocalView.current
    val accentColor = try {
        Color(android.graphics.Color.parseColor(accentColorHex))
    } catch (e: Exception) {
        SignalCyan
    }

    val qrScannerLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.StartActivityForResult()
    ) { result ->
        if (result.resultCode == android.app.Activity.RESULT_OK) {
            val data = result.data
            val scannedIp = data?.getStringExtra("ip")
            val scannedTailscaleIp = data?.getStringExtra("tailscaleIp")?.takeIf { it.isNotBlank() }
            val scannedPort = data?.getStringExtra("port")
            val scannedPin = data?.getStringExtra("pin")
            val scannedFingerprint = data?.getStringExtra("fingerprint")

            val targetIp = if (tailscaleMode && scannedTailscaleIp != null) scannedTailscaleIp else scannedIp
            if (targetIp != null && scannedPort != null && scannedPin != null && scannedFingerprint != null) {
                ip = targetIp
                if (isTailscaleIpv4(targetIp)) {
                    tailscaleIpDraft = targetIp
                } else {
                    lanIpDraft = targetIp
                }
                port = scannedPort
                pin = scannedPin
                fingerprint = scannedFingerprint
                fingerprintVerified = true
                showAdvancedIdentity = false
                val portInt = scannedPort.toIntOrNull()
                if (portInt != null) {
                    view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                    onConnect(targetIp.trim(), portInt, scannedPin.trim(), scannedFingerprint.trim())
                }
            }
        }
    }

    fun triggerScan() {
        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        tailscaleMode = false
        scanning = true
        scanStatus = null
        onScan { discoveredIp, discoveredPort, hostName, discoveredFingerprint ->
            ip = discoveredIp
            lanIpDraft = discoveredIp
            port = discoveredPort.toString()
            fingerprint = discoveredFingerprint
            fingerprintVerified = false
            scanning = false
            scanStatus = "Found: $hostName — verify code"
        }
    }

    fun toggleTailscaleMode() {
        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        val enabling = !tailscaleMode
        tailscaleMode = enabling
        scanning = false
        if (enabling) {
            if (!isTailscaleIpv4(ip)) lanIpDraft = ip
            ip = tailscaleIpDraft
            localTailscaleIp = detectLocalTailscaleIp()
            scanStatus = null
        } else {
            if (isTailscaleIpv4(ip)) tailscaleIpDraft = ip
            ip = lanIpDraft
            scanStatus = null
        }
    }

    // Auto-scan on first composition (skip when already in Tailscale mode)
    LaunchedEffect(Unit) {
        if (tailscaleMode) {
            localTailscaleIp = detectLocalTailscaleIp()
            return@LaunchedEffect
        }
        triggerScan()
        kotlinx.coroutines.delay(2000)
        if (scanning) {
            scanning = false
            if (scanStatus == null) scanStatus = "No PC found — enter IP manually."
        }
    }

    // Radar scanning wave pulse animation
    val infiniteTransition = rememberInfiniteTransition(label = "radar")
    val pulseScale by infiniteTransition.animateFloat(
        initialValue = 1.0f,
        targetValue = 1.6f,
        animationSpec = infiniteRepeatable(
            animation = tween(1200),
            repeatMode = RepeatMode.Restart
        ),
        label = "pulseScale"
    )
    val pulseAlpha by infiniteTransition.animateFloat(
        initialValue = 0.8f,
        targetValue = 0.0f,
        animationSpec = infiniteRepeatable(
            animation = tween(1200),
            repeatMode = RepeatMode.Restart
        ),
        label = "pulseAlpha"
    )

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            .background(
                Brush.radialGradient(
                    colors = listOf(accentColor.copy(alpha = 0.15f), Color.Transparent),
                    radius = 900f
                )
            )
            .padding(24.dp),
        contentAlignment = Alignment.Center
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .border(1.dp, accentColor.copy(alpha = 0.35f), RoundedCornerShape(18.dp))
                .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.9f), RoundedCornerShape(18.dp))
                .padding(24.dp)
                // No-op in the common case (content already fits); only engages in landscape,
                // where this card's full height (headline + QR + manual-entry fields) can exceed
                // the available screen height.
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.Center
        ) {
            Text("✦ Pair with your PC", style = MaterialTheme.typography.headlineSmall, color = MaterialTheme.colorScheme.onSurface)
            Text(
                "CrossDeck will scan your WiFi for a PC running the host app.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 4.dp, bottom = 20.dp)
            )

            // Scan row with visual pulsing radar overlay when scanning
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 10.dp)
            ) {
                Box(contentAlignment = Alignment.Center) {
                    if (scanning) {
                        Box(
                            modifier = Modifier
                                .size(48.dp)
                                .scale(pulseScale)
                                .alpha(pulseAlpha)
                                .border(2.dp, accentColor, RoundedCornerShape(24.dp))
                        )
                    }
                    OutlinedButton(
                        onClick = { triggerScan() },
                        enabled = !scanning && !connecting,
                        border = BorderStroke(1.dp, accentColor.copy(alpha = 0.6f)),
                        shape = RoundedCornerShape(8.dp),
                        colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.onSurface)
                    ) {
                        if (scanning) {
                            CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp, color = accentColor)
                            Spacer(Modifier.width(8.dp))
                            Text("Scanning…", color = MaterialTheme.colorScheme.onSurface)
                        } else {
                            Text("Scan WiFi", color = MaterialTheme.colorScheme.onSurface)
                        }
                    }
                }
                Spacer(Modifier.width(8.dp))
                OutlinedButton(
                    onClick = {
                        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                        val intent = Intent(context, QrScannerActivity::class.java)
                        qrScannerLauncher.launch(intent)
                    },
                    border = BorderStroke(1.dp, accentColor.copy(alpha = 0.6f)),
                    shape = RoundedCornerShape(8.dp),
                    enabled = !connecting,
                    colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.onSurface)
                ) {
                    Text("Scan QR", color = MaterialTheme.colorScheme.onSurface)
                }
                scanStatus?.let {
                    Spacer(Modifier.width(12.dp))
                    Text(
                        it,
                        style = MaterialTheme.typography.bodySmall,
                        color = if (it.startsWith("Found")) accentColor else MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }

            OutlinedButton(
                onClick = { toggleTailscaleMode() },
                enabled = !connecting,
                border = BorderStroke(1.dp, if (tailscaleMode) accentColor else accentColor.copy(alpha = 0.45f)),
                shape = RoundedCornerShape(8.dp),
                colors = ButtonDefaults.outlinedButtonColors(
                    containerColor = if (tailscaleMode) accentColor.copy(alpha = 0.14f) else Color.Transparent,
                    contentColor = if (tailscaleMode) accentColor else MaterialTheme.colorScheme.onSurface
                ),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = if (tailscaleMode) 12.dp else 20.dp)
            ) {
                Text(
                    if (tailscaleMode) "✓ Connecting via Tailscale" else "Connect via Tailscale",
                    color = if (tailscaleMode) accentColor else MaterialTheme.colorScheme.onSurface
                )
            }

            if (tailscaleMode) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(bottom = 16.dp)
                        .background(accentColor.copy(alpha = 0.08f), RoundedCornerShape(10.dp))
                        .border(1.dp, accentColor.copy(alpha = 0.3f), RoundedCornerShape(10.dp))
                        .padding(12.dp)
                ) {
                    Text(
                        text = if (localTailscaleIp != null) {
                            "Tailscale active ($localTailscaleIp). Enter your PC's Tailscale IP (100.x.y.z) or scan the PC QR code."
                        } else {
                            "Tailscale VPN not detected on this phone. Turn on Tailscale, then enter your PC's 100.x.y.z IP or scan QR."
                        },
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }

            OutlinedTextField(
                value = ip,
                onValueChange = {
                    ip = it
                    if (tailscaleMode) tailscaleIpDraft = it else lanIpDraft = it
                    fingerprint = ""
                    fingerprintVerified = false
                },
                label = { Text(if (tailscaleMode) "PC Tailscale IP Address" else "PC IP Address") },
                placeholder = if (tailscaleMode) ({ Text("100.x.y.z") }) else null,
                colors = OutlinedTextFieldDefaults.colors(
                    focusedTextColor = MaterialTheme.colorScheme.onSurface,
                    unfocusedTextColor = MaterialTheme.colorScheme.onSurface,
                    focusedBorderColor = accentColor,
                    unfocusedBorderColor = MaterialTheme.colorScheme.outline,
                    focusedLabelColor = accentColor,
                    unfocusedLabelColor = MaterialTheme.colorScheme.onSurfaceVariant,
                    focusedContainerColor = MaterialTheme.colorScheme.background,
                    unfocusedContainerColor = MaterialTheme.colorScheme.background
                ),
                shape = RoundedCornerShape(10.dp),
                modifier = Modifier.fillMaxWidth(),
                singleLine = true
            )
            Spacer(Modifier.height(12.dp))

            OutlinedTextField(
                value = port,
                onValueChange = {
                    port = it
                    fingerprint = ""
                    fingerprintVerified = false
                },
                label = { Text("Port") },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedTextColor = MaterialTheme.colorScheme.onSurface,
                    unfocusedTextColor = MaterialTheme.colorScheme.onSurface,
                    focusedBorderColor = accentColor,
                    unfocusedBorderColor = MaterialTheme.colorScheme.outline,
                    focusedLabelColor = accentColor,
                    unfocusedLabelColor = MaterialTheme.colorScheme.onSurfaceVariant,
                    focusedContainerColor = MaterialTheme.colorScheme.background,
                    unfocusedContainerColor = MaterialTheme.colorScheme.background
                ),
                shape = RoundedCornerShape(10.dp),
                modifier = Modifier.fillMaxWidth(),
                singleLine = true
            )
            Spacer(Modifier.height(12.dp))

            val securityCode = PairingSecurity.securityCode(fingerprint)
            if (securityCode != null) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.35f), RoundedCornerShape(10.dp))
                        .padding(12.dp)
                ) {
                    Text("PC security code", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelMedium)
                    Text(
                        securityCode,
                        color = accentColor,
                        style = MaterialTheme.typography.titleMedium.copy(fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold),
                        modifier = Modifier.padding(top = 2.dp)
                    )
                    Text(
                        if (fingerprintVerified) "PC verified — encrypted connection ready." else "Compare this code with the code shown on the PC.",
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(top = 4.dp)
                    )
                    OutlinedButton(
                        onClick = { fingerprintVerified = true },
                        enabled = !connecting && !fingerprintVerified,
                        border = BorderStroke(1.dp, accentColor.copy(alpha = 0.6f)),
                        shape = RoundedCornerShape(8.dp),
                        modifier = Modifier.padding(top = 8.dp)
                    ) {
                        Text(if (fingerprintVerified) "PC verified" else "Verify this PC", color = accentColor)
                    }
                }
            } else {
                Text(
                    "Scan WiFi or scan the PC QR code to identify it securely. Manual identity is available below.",
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodySmall
                )
            }
            TextButton(
                onClick = { showAdvancedIdentity = !showAdvancedIdentity },
                enabled = !connecting
            ) {
                Text(if (showAdvancedIdentity) "Hide advanced identity" else "Enter fingerprint manually", color = accentColor)
            }
            if (showAdvancedIdentity) {
                OutlinedTextField(
                    value = fingerprint,
                    onValueChange = {
                        fingerprint = it
                        fingerprintVerified = false
                    },
                    label = { Text("Advanced: full certificate fingerprint") },
                    supportingText = { Text("Use only when you cannot scan WiFi or QR.") },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Ascii),
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedTextColor = MaterialTheme.colorScheme.onSurface,
                        unfocusedTextColor = MaterialTheme.colorScheme.onSurface,
                        focusedBorderColor = accentColor,
                        unfocusedBorderColor = MaterialTheme.colorScheme.outline,
                        focusedLabelColor = accentColor,
                        unfocusedLabelColor = MaterialTheme.colorScheme.onSurfaceVariant,
                        focusedContainerColor = MaterialTheme.colorScheme.background,
                        unfocusedContainerColor = MaterialTheme.colorScheme.background
                    ),
                    shape = RoundedCornerShape(10.dp),
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true
                )
            }
            Spacer(Modifier.height(12.dp))

            OutlinedTextField(
                value = pin,
                onValueChange = { pin = it },
                label = { Text("PIN") },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedTextColor = MaterialTheme.colorScheme.onSurface,
                    unfocusedTextColor = MaterialTheme.colorScheme.onSurface,
                    focusedBorderColor = accentColor,
                    unfocusedBorderColor = MaterialTheme.colorScheme.outline,
                    focusedLabelColor = accentColor,
                    unfocusedLabelColor = MaterialTheme.colorScheme.onSurfaceVariant,
                    focusedContainerColor = MaterialTheme.colorScheme.background,
                    unfocusedContainerColor = MaterialTheme.colorScheme.background
                ),
                shape = RoundedCornerShape(10.dp),
                modifier = Modifier.fillMaxWidth(),
                singleLine = true
            )

            if (errorMessage != null) {
                Text(
                    errorMessage,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.padding(top = 12.dp)
                )
            }

            Button(
                onClick = {
                    view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                    val portInt = port.toIntOrNull() ?: return@Button
                    onConnect(ip.trim(), portInt, pin.trim(), fingerprint.trim())
                },
                enabled = !connecting && !scanning && ip.isNotBlank() && pin.isNotBlank() &&
                    fingerprint.isNotBlank() && fingerprintVerified,
                colors = ButtonDefaults.buttonColors(containerColor = accentColor, contentColor = MaterialTheme.colorScheme.background),
                shape = RoundedCornerShape(10.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 24.dp)
            ) {
                Text(if (connecting) "Connecting…" else "Connect", fontWeight = androidx.compose.ui.text.font.FontWeight.Bold)
            }
        }
    }
}
