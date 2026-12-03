package io.github.kuddev.pebrel.mobile.ui

import android.app.Activity
import android.app.Application
import android.content.Intent
import android.net.Uri
import android.util.Base64
import androidx.activity.compose.LocalActivityResultRegistryOwner
import androidx.activity.result.ActivityResultRegistry
import androidx.activity.result.ActivityResultRegistryOwner
import androidx.activity.result.contract.ActivityResultContract
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.core.app.ActivityOptionsCompat
import androidx.test.core.app.ApplicationProvider
import io.github.kuddev.pebrel.mobile.R
import io.github.kuddev.pebrel.mobile.connection.HostProfile
import io.github.kuddev.pebrel.mobile.connection.SshConnection
import io.github.kuddev.pebrel.mobile.session.SessionRepository
import io.github.kuddev.pebrel.mobile.session.SshRecoveryTest
import io.github.kuddev.pebrel.ssh.NativeSshException
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.*
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** Delivers an actual OpenDocument contract result into the production Compose attachment action. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [28], application = Application::class,
    shadows = [SshRecoveryTest.Terminal::class, TerminalAttachmentFlowTest.Connection::class],
    instrumentedPackages = ["io.github.kuddev.pebrel.terminal", "io.github.kuddev.pebrel.mobile.connection"])
@ConscryptMode(ConscryptMode.Mode.OFF)
class TerminalAttachmentFlowTest {
    @get:Rule val compose = createComposeRule()
    private val context get() = ApplicationProvider.getApplicationContext<Application>()
    private var displayedSession by mutableStateOf("")

    @Implements(value = SshConnection::class, isInAndroidSdk = false)
    class Connection {
        @Implementation fun query(command: String): JSONObject = JSONObject().put("status", 1).put("stdout", "")
        @Implementation fun probe() = Unit
        @Implementation fun sftp(request: JSONObject): JSONObject = server.request(request)
        companion object { lateinit var server: Server }
    }

    class Server {
        val directories = ConcurrentHashMap.newKeySet<String>().apply { add("/home/user") }
        val operations = CopyOnWriteArrayList<String>()
        val bytes = ByteArrayOutputStream()
        var target = ""
        @Volatile var failWriteOnce = false
        val uploadTokens = CopyOnWriteArrayList<String>()
        var releaseWrite = CountDownLatch(0)
        val writing = CountDownLatch(1)
        fun request(request: JSONObject): JSONObject {
            val op = request.getString("op")
            operations += op
            val path = request.optString("path").let { if (it == ".") "/home/user" else it }
            return when (op) {
                "stat" -> {
                    if (path !in directories) throw NativeSshException("SFTP_NOT_FOUND")
                    JSONObject().put("path", path).put("name", path.substringAfterLast('/'))
                        .put("kind", "directory").put("revision", "directory")
                }
                "mkdir" -> { directories.add(path); JSONObject() }
                "begin_upload" -> { target = path; uploadTokens += request.getString("token"); JSONObject().put("transfer", 7L) }
                "write_batch" -> {
                    writing.countDown()
                    check(releaseWrite.await(10, TimeUnit.SECONDS))
                    if (failWriteOnce) { failWriteOnce = false; throw NativeSshException("NETWORK") }
                    assertEquals(bytes.size().toLong(), request.getLong("offset"))
                    bytes.write(Base64.decode(request.getString("data"), Base64.NO_WRAP))
                    JSONObject().put("next_offset", bytes.size().toLong())
                }
                "commit" -> JSONObject().put("path", target)
                "close", "abort_upload" -> JSONObject()
                "remove" -> { directories.remove(path); JSONObject() }
                else -> error("Unexpected SFTP operation: $op")
            }
        }
    }

    private class Picker : ActivityResultRegistry(), ActivityResultRegistryOwner {
        override val activityResultRegistry: ActivityResultRegistry get() = this
        var request: Int? = null
        var launches = 0
        override fun <I, O> onLaunch(requestCode: Int, contract: ActivityResultContract<I, O>, input: I, options: ActivityOptionsCompat?) {
            request = requestCode
            launches++
        }
        fun finish(uri: Uri?) {
            dispatchResult(checkNotNull(request), if (uri == null) Activity.RESULT_CANCELED else Activity.RESULT_OK,
                if (uri == null) null else Intent().setData(uri))
            request = null
        }
    }

    private fun fixture(block: (SessionRepository, String, Picker, Uri, Server) -> Unit) {
        SshRecoveryTest.Terminal.started.clear()
        val server = Server().also { Connection.server = it }
        val repository = SessionRepository(context)
        val source = File.createTempFile("attachment", ".txt", context.cacheDir).apply { writeText("first upload") }
        val picker = Picker()
        try {
            val id = repository.ssh(HostProfile("fixture", "Fixture", "localhost", 22, "user"), charArrayOf())
            displayedSession = id
            val terminal = SshRecoveryTest.Terminal.started.single()
            terminal.callbacks.onTransportReady(terminal.real)
            compose.setContent {
                val sessions by repository.sessions.collectAsState()
                CompositionLocalProvider(LocalActivityResultRegistryOwner provides picker) {
                    MaterialTheme {
                        sessions.find { it.id == displayedSession }?.let {
                            val action = rememberTerminalAttachmentAction(it, repository) {}
                            Button(onClick = action.pick, enabled = !action.busy) { Text("Attach") }
                        }
                    }
                }
            }
            block(repository, id, picker, Uri.fromFile(source), server)
        } finally {
            server.releaseWrite.countDown()
            compose.runOnIdle { repository.closeAll() }
            source.delete()
        }
    }

    @Test fun pickerResultSurvivesReconnectionAndWaitsForTheSameTab() = fixture { repository, id, picker, uri, server ->
        compose.onNodeWithText("Attach").performClick()
        val original = SshRecoveryTest.Terminal.started.single()
        compose.runOnIdle {
            original.callbacks.onSessionFinished(original.real)
            repository.retrySsh(id)
        }
        compose.waitUntil(5000) { SshRecoveryTest.Terminal.started.size == 2 }
        compose.runOnIdle { picker.finish(uri) }
        assertTrue("picker result must wait for the same tab", compose.onAllNodesWithText(
            context.getString(R.string.attachment_uploading)).fetchSemanticsNodes().isNotEmpty())
        assertFalse(server.operations.contains("begin_upload"))
        val replacement = SshRecoveryTest.Terminal.started.last()
        compose.runOnIdle { replacement.callbacks.onTransportReady(replacement.real) }
        compose.waitUntil(5000) { repository.drafts.value[id]?.contains(server.target)?.let { it && server.target.isNotEmpty() } == true }
        assertEquals(1, picker.launches)
        assertEquals(1, server.operations.count { it == "commit" })
        assertEquals("first upload", server.bytes.toString(Charsets.UTF_8.name()))
        assertSame(replacement.real, repository.sessions.value.single().terminal)
    }

    @Test fun uploadKeepsItsTransferWhenTheRepositoryReplacesTheTransport() = fixture { repository, id, picker, uri, server ->
        server.failWriteOnce = true
        server.releaseWrite = CountDownLatch(1)
        val original = SshRecoveryTest.Terminal.started.single()
        val files = repository.sessions.value.single().files
        compose.onNodeWithText("Attach").performClick()
        compose.runOnIdle { picker.finish(uri) }
        compose.waitUntil(5000) { server.writing.count == 0L }
        compose.runOnIdle {
            original.callbacks.onSessionFinished(original.real)
            repository.retrySsh(id)
        }
        compose.waitUntil(5000) { SshRecoveryTest.Terminal.started.size == 2 }
        val replacement = SshRecoveryTest.Terminal.started.last()
        compose.runOnIdle { replacement.callbacks.onTransportReady(replacement.real) }
        server.releaseWrite.countDown()
        try { compose.waitUntil(5000) { !repository.drafts.value[id].isNullOrEmpty() } }
        catch (_: ComposeTimeoutException) { fail("upload must survive replacement of the same tab transport") }
        assertSame(files, repository.sessions.value.single().files)
        assertEquals(2, server.uploadTokens.size)
        assertEquals(1, server.uploadTokens.toSet().size)
        assertEquals(1, server.operations.count { it == "commit" })
        assertEquals("first upload", server.bytes.toString(Charsets.UTF_8.name()))
    }

    @Test fun switchingTabsRejectsThePreviousTabsPickerResult() = fixture { repository, _, picker, uri, server ->
        compose.onNodeWithText("Attach").performClick()
        compose.runOnIdle {
            displayedSession = repository.ssh(HostProfile("other", "Other", "other.invalid", 22, "user"), charArrayOf())
            val other = SshRecoveryTest.Terminal.started.last()
            other.callbacks.onTransportReady(other.real)
        }
        compose.runOnIdle { picker.finish(uri) }
        assertTrue(server.operations.isEmpty())
        assertTrue(repository.drafts.value.isEmpty())
    }

    @Test fun cancellingThePickerLeavesTheExistingShellAndDraftUntouched() = fixture { repository, id, picker, _, server ->
        val terminal = SshRecoveryTest.Terminal.started.single()
        repository.setDraft(id, "unfinished ")
        compose.onNodeWithText("Attach").performClick()
        compose.runOnIdle { picker.finish(null) }
        assertEquals("unfinished ", repository.drafts.value[id])
        assertTrue(server.operations.isEmpty())
        assertFalse(terminal.closed)
        assertEquals("ready", repository.sessions.value.single().status)
    }

    @Test fun cancellingAnUploadClosesOnlyItsTransfer() = fixture { repository, id, picker, uri, server ->
        server.releaseWrite = CountDownLatch(1)
        val terminal = SshRecoveryTest.Terminal.started.single()
        compose.onNodeWithText("Attach").performClick()
        compose.runOnIdle { picker.finish(uri) }
        compose.waitUntil(5000) { server.writing.count == 0L }
        compose.onNodeWithText(context.getString(R.string.cancel)).performClick()
        server.releaseWrite.countDown()
        compose.waitUntil(5000) { server.operations.contains("abort_upload") }
        compose.onNodeWithText(context.getString(R.string.attachment_uploading)).assertDoesNotExist()
        assertFalse(server.operations.contains("commit"))
        assertTrue(server.operations.contains("close"))
        assertTrue(repository.drafts.value[id].isNullOrEmpty())
        assertFalse(terminal.closed)
        assertEquals("ready", repository.sessions.value.single().status)
    }

    @Test fun closingTheTabRejectsAnOldPickerResult() = fixture { repository, id, picker, uri, server ->
        compose.onNodeWithText("Attach").performClick()
        compose.runOnIdle { repository.closeTerminal(id) }
        compose.runOnIdle { picker.finish(uri) }
        assertTrue(server.operations.isEmpty())
        assertTrue(repository.drafts.value.isEmpty())
    }
}
