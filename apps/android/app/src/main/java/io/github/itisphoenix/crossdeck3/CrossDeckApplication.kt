package io.github.itisphoenix.crossdeck3

import android.app.Application
import android.content.Context
import android.util.AtomicFile
import uniffi.platform_android_bridge.Client
import java.io.File
import java.io.FileNotFoundException
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

class CrossDeckApplication : Application() {
    private val clientInitLock = Any()
    @Volatile private var client: Client? = null
    @Volatile private var nearbyStatus = "Nearby discovery is optional"

    fun client(): Client {
        val existing = client
        if (existing != null) return existing
        return synchronized(clientInitLock) {
            client ?: MasterKey.loadOrCreate(this).let { key ->
                try { Client(filesDir.absolutePath, android.os.Build.MODEL, "android", key).also { client = it } }
                finally { key.fill(0) }
            }
        }
    }

    fun snapshot(): String = client().snapshot()
    fun command(json: String) = client().command(json)
    fun networkChanged() { client?.networkChanged() }
    fun networkAvailable() { client?.networkAvailable() }
    fun clipboardSendText(text: String) = client().clipboardSendText(text)
    fun clipboardSendHtml(html: String, plainText: String?) = client().clipboardSendHtml(html, plainText)
    fun clipboardSendImage(mimeType: String, data: ByteArray, width: Int?, height: Int?) =
        client().clipboardSendImage(mimeType, data, width?.toUInt(), height?.toUInt())
    fun clipboardHistory(query: String, kindStr: String?, pinnedOnly: Boolean, limit: Long): String =
        client().clipboardHistory(query, kindStr, pinnedOnly, limit.toUInt())
    fun clipboardGet(id: String): String = client().clipboardGet(id)
    fun clipboardPollLatest(): String? = client?.clipboardPollLatest()
    fun clipboardWaitLatest(timeoutMs: Long): uniffi.platform_android_bridge.BridgeClipboardItem? =
        client?.clipboardWaitLatest(timeoutMs.toUInt())
    fun transferSendFiles(peerId: String, paths: List<String>, priority: String?): String =
        client().transferSendFiles(peerId, paths, priority)
    fun transferPause(transferId: String) = client().transferPause(transferId)
    fun transferResume(transferId: String) = client().transferResume(transferId)
    fun transferCancel(transferId: String, reason: String) = client().transferCancel(transferId, reason)
    fun transferGetProgress(transferId: String): uniffi.platform_android_bridge.BridgeTransferProgress? =
        client().transferGetProgress(transferId)
    fun transferList(limit: Long): String = client().transferList(limit.toUInt())
    fun transferGetDownloadDir(): String = client().transferGetDownloadDir()
    fun transferSetDownloadDir(dir: String) = client().transferSetDownloadDir(dir)
    fun nearbyStatus() = nearbyStatus
    fun setNearbyStatus(status: String) { nearbyStatus = status }
    fun shutdown() {
        val toShutdown = synchronized(clientInitLock) {
            val c = client
            client = null
            c
        }
        toShutdown?.shutdown()
    }
}

private object MasterKey {
    private const val alias = "crossdeck.master.v1"
    private const val fileName = "master-key.wrap"
    private const val prefix = "CDK1"

    fun loadOrCreate(context: Context): ByteArray {
        val atomicFile = AtomicFile(File(context.filesDir, fileName))
        val keyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val bytes = try {
            atomicFile.openRead().use { it.readBytes() }
        } catch (_: FileNotFoundException) {
            null
        }
        if (bytes != null) {
            check(bytes.size > 4 + 12 + 16 && String(bytes, 0, 4, Charsets.US_ASCII) == prefix) { "CrossDeck key file is invalid; local trust was not replaced." }
            val iv = bytes.copyOfRange(4, 16)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, getKey(keyStore, create = false), GCMParameterSpec(128, iv))
            return cipher.doFinal(bytes.copyOfRange(16, bytes.size)).also { check(it.size == 32) { "CrossDeck key has an invalid length." } }
        }
        val interrupted = listOf("$fileName.new", "$fileName.bak", "$fileName.tmp").any { File(context.filesDir, it).exists() }
        val storedTrust = listOf("devices.sqlite", "devices.sqlite-wal", "devices.sqlite-shm").any { File(context.filesDir, it).exists() }
        check(!storedTrust && !keyStore.containsAlias(alias) && !interrupted) {
            "CrossDeck cannot find the key for saved trust. Restore the protected key and app data together, or clear CrossDeck app data to pair again; saved trust was not replaced."
        }
        val master = ByteArray(32).also(SecureRandom()::nextBytes)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, getKey(keyStore, create = true))
        val wrapped = prefix.toByteArray(Charsets.US_ASCII) + cipher.iv + cipher.doFinal(master)
        val output = atomicFile.startWrite()
        try {
            output.write(wrapped)
            atomicFile.finishWrite(output)
        } catch (failure: Throwable) {
            atomicFile.failWrite(output)
            master.fill(0)
            throw failure
        }
        return master
    }

    private fun getKey(store: KeyStore, create: Boolean): SecretKey {
        (store.getKey(alias, null) as? SecretKey)?.let { return it }
        check(create) { "CrossDeck cannot unlock saved trust. Restore the Android Keystore key with the protected app data, or clear CrossDeck app data to pair again; no replacement key was created." }
        return KeyGenerator.getInstance("AES", "AndroidKeyStore").run {
            init(android.security.keystore.KeyGenParameterSpec.Builder(alias, android.security.keystore.KeyProperties.PURPOSE_ENCRYPT or android.security.keystore.KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(android.security.keystore.KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(android.security.keystore.KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256).build())
            generateKey()
        }
    }
}
