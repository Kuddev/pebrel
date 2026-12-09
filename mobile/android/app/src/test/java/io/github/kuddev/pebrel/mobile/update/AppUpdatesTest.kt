package io.github.kuddev.pebrel.mobile.update

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.*
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.SocketPolicy
import java.util.concurrent.TimeUnit
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [28])
class AppUpdatesTest {
    private fun release(tag: String = "v2.6.6", preview: Boolean = true): JSONObject {
        val name = "Pebrel-$tag-android-universal${if (preview) "-preview" else ""}.apk"
        return JSONObject().put("tag_name", tag).put("html_url", "https://github.com/Kuddev/pebrel/releases/tag/$tag")
            .put("draft", false).put("prerelease", false).put("assets", JSONArray().put(JSONObject()
                .put("name", name).put("size", 33000000)
                .put("browser_download_url", "https://github.com/Kuddev/pebrel/releases/download/$tag/$name")))
    }

    private fun nextVersion(context: Context): String {
        val installed = context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()
        return "${installed.substringBefore('.').toLong() + 1}.0.0"
    }

    @Test fun successfulChecksCacheForSixHoursAndManualChecksRefresh() = runBlocking {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val newer = nextVersion(context)
        context.getSharedPreferences("app_updates", Context.MODE_PRIVATE).edit().clear().commit()
        MockWebServer().use { server ->
            var now = 1_000_000L
            fun checker() = AppUpdates(context, OkHttpClient(), server.url("/latest").toString(), { now })
            repeat(3) { server.enqueue(MockResponse().setBody(release("v$newer", preview = false).toString())) }
            val updates = checker()
            updates.check()
            assertEquals(newer, updates.state.value.release?.version)
            updates.dismiss()
            val restored = checker()
            assertEquals(newer, restored.state.value.release?.version)
            assertEquals(newer, restored.state.value.dismissedVersion)
            restored.check()
            assertEquals(1, server.requestCount)
            restored.check(force = true)
            assertEquals(2, server.requestCount)
            now += TimeUnit.HOURS.toMillis(6)
            restored.check()
            assertEquals(3, server.requestCount)
            assertTrue(restored.state.value.checked)
        }
    }

    @Test fun failureAndCancellationReleaseTheRequestLockAndRemainRetryable() = runBlocking {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val newer = nextVersion(context)
        context.getSharedPreferences("app_updates", Context.MODE_PRIVATE).edit().clear().commit()
        MockWebServer().use { server ->
            val updates = AppUpdates(context, OkHttpClient(), server.url("/latest").toString())
            server.enqueue(MockResponse().setResponseCode(503))
            updates.check()
            assertTrue(updates.state.value.failed)
            assertFalse(updates.state.value.checked)
            server.takeRequest()
            server.enqueue(MockResponse().setSocketPolicy(SocketPolicy.NO_RESPONSE))
            val pending = launch(Dispatchers.Default) { updates.check() }
            assertNotNull(withContext(Dispatchers.IO) { server.takeRequest(5, TimeUnit.SECONDS) })
            updates.check(force = true)
            assertEquals(2, server.requestCount)
            pending.cancelAndJoin()
            assertFalse(updates.state.value.checking)
            server.enqueue(MockResponse().setBody(release("v$newer", preview = false).toString()))
            updates.check()
            assertFalse(updates.state.value.failed)
            assertEquals(newer, updates.state.value.release?.version)
        }
    }

    @Test fun selectsThePublishedAndroidPreviewAsset() {
        val result = parseAppRelease(release().toString(), "2.6.5-preview", preview = true)
        assertEquals("2.6.6", result?.version)
        assertTrue(result!!.apkUrl.endsWith("-android-universal-preview.apk"))
    }
    @Test fun comparesNumericVersionsAndNeverDowngradesDevelopmentBuilds() {
        assertNotNull(parseAppRelease(release("v2.6.10").toString(), "2.6.9-preview", true))
        assertNull(parseAppRelease(release().toString(), "2.6.6-ui.20261209-preview", true))
        assertNull(parseAppRelease(release().toString(), "2.7.0-preview", true))
        assertNull(parseAppRelease(release().toString(), "unknown", true))
    }
    @Test fun skipsWrongPackagesDraftsAndPrereleases() {
        assertNull(parseAppRelease(release().toString(), "2.6.5", false))
        assertNull(parseAppRelease(release(preview = false).toString(), "2.6.5", true))
        assertNull(parseAppRelease(release().put("draft", true).toString(), "2.6.5", true))
        assertNull(parseAppRelease(release().put("prerelease", true).toString(), "2.6.5", true))
    }
    @Test fun rejectsAssetRedirectsAndLookalikeDownloadHosts() {
        for (url in listOf("http://github.com/Kuddev/pebrel/releases/download/v2.6.6/file.apk",
            "https://github.com.attacker.example/file.apk", "https://github.com/other/project/file.apk")) {
            val payload = release()
            payload.getJSONArray("assets").getJSONObject(0).put("browser_download_url", url)
            assertNull(parseAppRelease(payload.toString(), "2.6.5-preview", true))
        }
    }
    @Test fun doesNotOfferIncompleteOrMissingAndroidAssets() {
        val payload = release()
        payload.getJSONArray("assets").getJSONObject(0).put("size", 0)
        assertNull(parseAppRelease(payload.toString(), "2.6.5", true))
        assertNull(parseAppRelease(release().put("assets", JSONArray()).toString(), "2.6.5", true))
    }
}
