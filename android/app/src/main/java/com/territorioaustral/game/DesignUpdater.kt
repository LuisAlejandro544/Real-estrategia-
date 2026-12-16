// android/app/src/main/java/com/territorioaustral/game/DesignUpdater.kt
// Propósito: Gestor asíncrono (Coroutines + OkHttp) para descargar paquetes .zip
// de diseños modificados (.lua y .txt) desde GitHub Releases hacia la carpeta `mods/`.
// Por defecto está activo en compilaciones Debug (`BuildConfig.DEBUG`) y desactivado en Release,
// respetando siempre la preferencia elegida por el usuario en Ajustes.

package com.territorioaustral.game

import android.content.Context
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONArray
import java.io.ByteArrayInputStream
import java.io.File
import java.time.Instant
import java.util.concurrent.TimeUnit
import java.util.zip.ZipInputStream

data class DesignSyncResult(
    val updatedFiles: Int,
    val statusMessage: String
)

class DesignUpdater(
    context: Context,
    private val modsDir: File,
    private val scope: CoroutineScope
) {
    private val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private var activeJob: Job? = null

    private val client = OkHttpClient.Builder()
        .connectTimeout(10, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .followRedirects(true)
        .followSslRedirects(true)
        .build()

    fun isEnabled(): Boolean {
        return if (prefs.contains(KEY_ALLOW_DESIGNS)) {
            prefs.getBoolean(KEY_ALLOW_DESIGNS, BuildConfig.DEBUG)
        } else {
            BuildConfig.DEBUG
        }
    }

    fun setEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_ALLOW_DESIGNS, enabled).apply()
        if (!enabled) {
            activeJob?.cancel()
            activeJob = null
        }
    }

    fun syncInBackground(onFinished: (Int, String) -> Unit) {
        if (!isEnabled()) {
            onFinished(0, "Descarga de diseños denegada")
            return
        }
        activeJob?.cancel()
        activeJob = scope.launch {
            val result = withContext(Dispatchers.IO) {
                downloadPendingDesigns()
            }
            onFinished(result.updatedFiles, result.statusMessage)
        }
    }

    private fun downloadPendingDesigns(): DesignSyncResult {
        return try {
            val request = Request.Builder()
                .url(BuildConfig.DESIGN_RELEASES_API)
                .header("Accept", "application/vnd.github+json")
                .header("User-Agent", "TerritorioAustral-Android")
                .build()

            val bodyJson = client.newCall(request).execute().use { resp ->
                if (!resp.isSuccessful) {
                    return DesignSyncResult(0, "GitHub HTTP ${resp.code}")
                }
                resp.body?.string() ?: return DesignSyncResult(0, "Respuesta vacía")
            }

            val releases = JSONArray(bodyJson)
            val appliedIds = prefs.getStringSet(KEY_APPLIED_RELEASES, emptySet())?.toMutableSet()
                ?: mutableSetOf()

            data class CandidateRelease(
                val id: String,
                val tag: String,
                val publishedMs: Long,
                val zipUrl: String
            )

            val pending = mutableListOf<CandidateRelease>()
            val minAllowedEpoch = BuildConfig.BUILD_TIME_EPOCH_MS - 120_000L

            for (i in 0 until releases.length()) {
                val rel = releases.optJSONObject(i) ?: continue
                if (rel.optBoolean("draft", false) || rel.optBoolean("prerelease", false)) {
                    continue
                }
                val tag = rel.optString("tag_name", "")
                if (!tag.startsWith("design-")) {
                    continue
                }
                val relId = rel.optLong("id", 0L).toString()
                if (relId == "0" || appliedIds.contains(relId)) {
                    continue
                }
                val publishedStr = rel.optString("published_at", "")
                val publishedMs = runCatching { Instant.parse(publishedStr).toEpochMilli() }
                    .getOrDefault(0L)
                if (publishedMs > 0L && publishedMs < minAllowedEpoch) {
                    continue
                }

                val assets = rel.optJSONArray("assets") ?: continue
                var zipUrl: String? = null
                for (aIdx in 0 until assets.length()) {
                    val asset = assets.optJSONObject(aIdx) ?: continue
                    val assetName = asset.optString("name", "")
                    val dlUrl = asset.optString("browser_download_url", "")
                    if (assetName.endsWith(".zip", ignoreCase = true) && dlUrl.isNotEmpty()) {
                        zipUrl = dlUrl
                        break
                    }
                }
                if (zipUrl != null) {
                    pending.add(CandidateRelease(relId, tag, publishedMs, zipUrl))
                }
            }

            if (pending.isEmpty()) {
                return DesignSyncResult(0, "Diseños al día")
            }

            pending.sortBy { it.publishedMs }
            var totalExtracted = 0

            for (candidate in pending) {
                val zipReq = Request.Builder()
                    .url(candidate.zipUrl)
                    .header("User-Agent", "TerritorioAustral-Android")
                    .build()

                val zipBytes = client.newCall(zipReq).execute().use { resp ->
                    if (!resp.isSuccessful) {
                        Log.w(TAG, "Fallo descargando ${candidate.tag}: HTTP ${resp.code}")
                        null
                    } else {
                        resp.body?.bytes()
                    }
                } ?: continue

                val extracted = extractDesignZip(zipBytes)
                totalExtracted += extracted
                appliedIds.add(candidate.id)
                prefs.edit().putStringSet(KEY_APPLIED_RELEASES, appliedIds).apply()
            }

            if (totalExtracted > 0) {
                DesignSyncResult(totalExtracted, "Actualizados $totalExtracted archivos de diseño")
            } else {
                DesignSyncResult(0, "Diseños al día")
            }
        } catch (t: Throwable) {
            Log.w(TAG, "Error comprobando diseños en GitHub Releases", t)
            DesignSyncResult(0, "Sin conexión al servidor de diseños")
        }
    }

    private fun extractDesignZip(zipBytes: ByteArray): Int {
        val canonicalRoot = modsDir.canonicalFile
        var extractedCount = 0

        ZipInputStream(ByteArrayInputStream(zipBytes)).use { zis ->
            var entry = zis.nextEntry
            while (entry != null) {
                val name = entry.name.replace('\\', '/').trimStart('/')
                if (!entry.isDirectory && isAllowedDesignPath(name)) {
                    val target = File(canonicalRoot, name)
                    val targetCanonical = target.canonicalFile
                    if (targetCanonical.path.startsWith(canonicalRoot.path + File.separator)) {
                        targetCanonical.parentFile?.mkdirs()
                        val tmpFile = File(targetCanonical.parentFile, "${targetCanonical.name}.tmp")
                        tmpFile.outputStream().use { out ->
                            zis.copyTo(out)
                        }
                        if (targetCanonical.exists()) {
                            targetCanonical.delete()
                        }
                        if (tmpFile.renameTo(targetCanonical)) {
                            extractedCount++
                        } else {
                            tmpFile.delete()
                        }
                    }
                }
                zis.closeEntry()
                entry = zis.nextEntry
            }
        }
        return extractedCount
    }

    private fun isAllowedDesignPath(relPath: String): Boolean {
        val allowedExt = relPath.endsWith(".txt", ignoreCase = true) ||
            relPath.endsWith(".lua", ignoreCase = true)
        val allowedDir = relPath.startsWith("gui/") || relPath.startsWith("lua/")
        return allowedExt && allowedDir
    }

    companion object {
        private const val TAG = "TerritorioAustral"
        private const val PREFS_NAME = "territorio_austral_prefs"
        private const val KEY_ALLOW_DESIGNS = "allow_design_downloads"
        private const val KEY_APPLIED_RELEASES = "applied_design_release_ids"
    }
}
