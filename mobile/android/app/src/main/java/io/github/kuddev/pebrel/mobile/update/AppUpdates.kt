package io.github.kuddev.pebrel.mobile.update

import android.content.Context
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withContext
import okhttp3.Call
import okhttp3.Callback
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import org.json.JSONObject
import java.io.IOException
import java.net.URI
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

internal data class AppRelease(val version: String, val pageUrl: String, val apkUrl: String)
internal data class UpdateState(
    val checking: Boolean = false,
    val checked: Boolean = false,
    val release: AppRelease? = null,
    val failed: Boolean = false,
    val dismissedVersion: String? = null,
)

/** Foreground checks share one request and never download or install an APK automatically. */
internal class AppUpdates(
    context: Context,
    private val client: OkHttpClient = OkHttpClient.Builder().connectTimeout(8, TimeUnit.SECONDS)
        .callTimeout(20, TimeUnit.SECONDS).followRedirects(false).build(),
    private val endpoint: String = "https://api.github.com/repos/Kuddev/pebrel/releases/latest",
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private val app = context.applicationContext
    private val preferences = app.getSharedPreferences("app_updates", Context.MODE_PRIVATE)
    val installedVersion: String = app.packageManager.getPackageInfo(app.packageName, 0).versionName.orEmpty()
    private val mutable = MutableStateFlow(UpdateState(
        dismissedVersion = preferences.getString("dismissed", null),
        release = preferences.getString("release", null)?.let { body ->
            runCatching { parseAppRelease(body, installedVersion, app.packageName.endsWith(".preview")) }.getOrNull()
        },
    ))
    val state = mutable.asStateFlow()
    private val lock = Mutex()

    suspend fun check(force: Boolean = false) {
        if (!lock.tryLock()) return
        try {
            val now = clock()
            val previous = preferences.getLong("last_success", 0)
            val interval = now - previous
            if (!force && previous > 0 && interval in 0 until TimeUnit.HOURS.toMillis(6)) return
            mutable.value = mutable.value.copy(checking = true, failed = false)
            val request = Request.Builder().url(endpoint)
                .header("Accept", "application/vnd.github+json")
                .header("User-Agent", "Pebrel-Android/$installedVersion").build()
            val body = client.newCall(request).await().use { response ->
                if (!response.isSuccessful) throw IOException("Release check HTTP ${response.code}")
                val source = response.body?.source() ?: throw IOException("Empty release response")
                withContext(Dispatchers.IO) {
                    if (source.request(512 * 1024L + 1)) throw IOException("Release response exceeds limit")
                    source.readUtf8()
                }
            }
            val release = parseAppRelease(body, installedVersion, app.packageName.endsWith(".preview"))
            preferences.edit().putLong("last_success", now).putString("release", body).apply()
            mutable.value = mutable.value.copy(checking = false, checked = true, failed = false, release = release)
        } catch (cancelled: CancellationException) {
            mutable.value = mutable.value.copy(checking = false)
            throw cancelled
        } catch (_: Exception) {
            mutable.value = mutable.value.copy(checking = false, failed = true)
        } finally { lock.unlock() }
    }

    fun dismiss() {
        val version = state.value.release?.version ?: return
        preferences.edit().putString("dismissed", version).apply()
        mutable.value = mutable.value.copy(dismissedVersion = version)
    }
}

private suspend fun Call.await(): Response = suspendCancellableCoroutine { continuation ->
    continuation.invokeOnCancellation { cancel() }
    enqueue(object : Callback {
        override fun onFailure(call: Call, error: IOException) {
            if (continuation.isActive) continuation.resumeWithException(error)
        }
        override fun onResponse(call: Call, response: Response) {
            continuation.resume(response, onCancellation = { _, value, _ -> value.close() })
        }
    })
}

internal fun parseAppRelease(body: String, installedVersion: String, preview: Boolean): AppRelease? {
    val json = JSONObject(body)
    if (json.optBoolean("draft") || json.optBoolean("prerelease")) return null
    val tag = json.getString("tag_name")
    val remote = releaseVersion(tag) ?: return null
    val installed = releaseVersion(installedVersion) ?: return null
    val newer = remote.zip(installed).firstOrNull { (a, b) -> a != b }?.let { (a, b) -> a > b } ?: false
    if (!newer) return null
    val pageUrl = json.getString("html_url")
    if (!officialUrl(pageUrl, "/Kuddev/pebrel/releases/tag/$tag")) return null
    val assets = json.getJSONArray("assets")
    for (i in 0 until assets.length()) {
        val asset = assets.getJSONObject(i)
        val name = asset.getString("name")
        if (name != "Pebrel-$tag-android-universal${if (preview) "-preview" else ""}.apk") continue
        val url = asset.getString("browser_download_url")
        if (officialUrl(url, "/Kuddev/pebrel/releases/download/$tag/$name") && asset.optLong("size") > 0) {
            return AppRelease(tag.removePrefix("v"), pageUrl, url)
        }
    }
    return null
}

private fun releaseVersion(value: String): List<Long>? =
    Regex("^v?(\\d+)\\.(\\d+)\\.(\\d+)(?:[-+].*)?$").matchEntire(value)?.groupValues?.drop(1)
        ?.map { it.toLongOrNull() ?: return null }

private fun officialUrl(value: String, path: String): Boolean = runCatching {
    val uri = URI(value)
    uri.scheme == "https" && uri.host == "github.com" && uri.port == -1 && uri.userInfo == null &&
        uri.path == path && uri.query == null && uri.fragment == null
}.getOrDefault(false)
