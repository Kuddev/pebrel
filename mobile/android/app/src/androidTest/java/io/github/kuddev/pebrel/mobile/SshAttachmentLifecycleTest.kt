package io.github.kuddev.pebrel.mobile

import android.content.ContentValues
import android.content.Intent
import android.os.Environment
import android.provider.MediaStore
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import io.github.kuddev.pebrel.mobile.connection.HostProfile
import io.github.kuddev.pebrel.mobile.connection.SshConnection
import io.github.kuddev.pebrel.mobile.session.SessionRepository
import kotlinx.coroutines.*
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.UUID

/** Real Activity, DocumentsUI, terminal and OpenSSH/SFTP; all input data is synthetic. */
@RunWith(AndroidJUnit4::class)
class SshAttachmentLifecycleTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val device = UiDevice.getInstance(instrumentation)
    private val repository get() = (context.applicationContext as PebrelApplication).sessions
    private val args get() = InstrumentationRegistry.getArguments()
    private val host get() = HostProfile("resume-fixture", "Resume fixture", args.getString("sshHost") ?: "10.0.2.2",
        args.getString("sshPort")?.toInt() ?: 2222, args.getString("sshUser") ?: "pebreltest",
        fingerprint = requireNotNull(args.getString("sshFingerprint")))

    private suspend fun await(stage: String, condition: () -> Boolean) {
        try { withTimeout(20_000) { while (!condition()) delay(50) } }
        catch (failure: TimeoutCancellationException) { throw AssertionError(stage, failure) }
    }

    private fun launch(): MainActivity = instrumentation.startActivitySync(Intent(context, MainActivity::class.java)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)) as MainActivity

    private fun label(resource: Int) = context.getString(resource)
    private fun clickText(resource: Int) {
        val item = device.wait(Until.findObject(By.text(label(resource))), 5_000)
        assertNotNull("Missing ${label(resource)}", item)
        item.click()
    }
    private fun clickDescription(resource: Int) {
        val item = device.wait(Until.findObject(By.desc(label(resource))), 5_000)
        assertNotNull("Missing ${label(resource)}", item)
        item.click()
    }
    private fun evidence(name: String) {
        // The test runner uninstalls its APKs before the host collects evidence.
        val root = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS),
            "pebrel-attachment-lifecycle").apply { check(isDirectory || mkdirs()) }
        check(device.takeScreenshot(File(root, "$name.png")))
        File(root, "$name.json").writeText(org.json.JSONObject().put("stage", name)
            .put("sessions", org.json.JSONArray(repository.sessions.value.map {
                org.json.JSONObject().put("id", it.id).put("status", it.status)
                    .put("terminalIdentity", System.identityHashCode(it.terminal))
            })).toString(2))
    }

    private fun document(large: Boolean = false): Pair<android.net.Uri, String> {
        val name = "pebrel-attachment-${UUID.randomUUID()}.txt"
        val uri = checkNotNull(context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI,
            ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, name)
                put(MediaStore.MediaColumns.MIME_TYPE, "text/plain")
                put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }))
        context.contentResolver.openOutputStream(uri)!!.use { output ->
            if (large) {
                val chunk = ByteArray(64 * 1024) { 65 }
                repeat(240) { output.write(chunk) }
            } else output.write("first picker upload\n".toByteArray())
        }
        context.contentResolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
        return uri to name
    }

    private fun selectDocument(name: String) {
        var item = device.wait(Until.findObject(By.text(name)), 5_000)
        if (item == null) {
            val drawer = device.findObject(By.desc("Show roots")) ?: device.findObject(By.desc("Open navigation drawer"))
            drawer?.click()
            device.wait(Until.findObject(By.text("Downloads")), 3_000)?.click()
            item = device.wait(Until.findObject(By.text(name)), 5_000)
        }
        assertNotNull("Synthetic document is available in DocumentsUI", item)
        item.click()
    }

    private fun connection(id: String): SshConnection {
        val field = SessionRepository::class.java.getDeclaredField("sshConnections").apply { isAccessible = true }
        @Suppress("UNCHECKED_CAST")
        return checkNotNull((field.get(repository) as Map<String, SshConnection>)[id])
    }

    private suspend fun openConversation(id: String, draft: String) {
        // A foreground process on the isolated SSH peer enables the real conversation header action.
        assertTrue(repository.sessions.value.single().terminal.sendText("bash -c 'exec -a codex sleep 180'\r"))
        await("conversation action visible for the foreground SSH process") { device.hasObject(By.desc(label(R.string.chat_title))) }
        clickDescription(R.string.chat_title)
        await("SSH conversation loaded") { device.hasObject(By.text(label(R.string.chat_empty))) && inConversation() }
        val editor = device.wait(Until.findObject(By.clazz("android.widget.EditText").enabled(true)), 5_000)
        assertNotNull("Conversation has a writable draft", editor)
        editor.text = draft
        await("draft entered in the conversation") { repository.drafts.value[id] == draft }
    }

    private fun inConversation() = device.hasObject(By.desc(label(R.string.chat_immersive))) &&
        device.hasObject(By.desc(label(R.string.chat_terminal)))

    private suspend fun openConversationPicker() {
        assertTrue("Attach from the conversation", inConversation())
        clickDescription(R.string.composer_tools)
        clickText(R.string.composer_attach)
        await("conversation launched DocumentsUI") { device.currentPackageName?.contains("documentsui") == true }
    }

    private suspend fun verifyConversationUpload(id: String, name: String, draft: String) {
        await("first selection appended to the visible conversation draft") {
            inConversation() && repository.drafts.value[id]?.let { value ->
                value.startsWith("$draft '/") && value.endsWith("/$name' ") &&
                    device.hasObject(By.clazz("android.widget.EditText").text(value))
            } == true
        }
        val path = repository.drafts.value.getValue(id).removePrefix("$draft '").removeSuffix("' ")
        val files = checkNotNull(repository.sessions.value.single().files)
        assertEquals(name, path.substringAfterLast('/'))
        assertEquals("first picker upload\n", files.preview(path).bytes.toString(Charsets.UTF_8))
    }

    @Test fun conversationShortBackgroundKeepsItsTransportAndDraft() = runBlocking {
        fixture { _, id, _ ->
            val draft = "unsent before Home"
            openConversation(id, draft)
            val before = connection(id)
            device.pressHome()
            await("Home covered the conversation") { device.currentPackageName != context.packageName }
            delay(1_000)
            context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP))
            await("original conversation returned") { device.currentPackageName == context.packageName && inConversation() }
            // Observe beyond the five-second resume probe deadline, then perform a real SFTP round trip.
            delay(6_000)
            assertTrue(repository.sessions.value.single().files!!.stat(".").directory)
            assertSame(before, connection(id))
            assertEquals("ready", repository.sessions.value.single().status)
            assertTrue(device.hasObject(By.clazz("android.widget.EditText").text(draft)))
            evidence("conversation-background-returned")
        }
    }

    @Test fun conversationUploadsTheFirstSelectedFileOnTheSameTransport() = runBlocking {
        fixture { _, id, name ->
            val draft = "attach on first selection"
            openConversation(id, draft)
            val before = connection(id)
            openConversationPicker()
            selectDocument(name)
            verifyConversationUpload(id, name, draft)
            assertSame(before, connection(id))
            evidence("conversation-first-selection")
        }
    }

    @Test fun conversationPickerSocketLossKeepsFirstFileAndUnsentDraft() = runBlocking {
        fixture { _, id, name ->
            val draft = "keep this unsent draft"
            openConversation(id, draft)
            val before = connection(id)
            openConversationPicker()
            withContext(Dispatchers.IO) { before.close() }
            // Select exactly once. The app owns reconnect timing; no test retry or second pick.
            selectDocument(name)
            verifyConversationUpload(id, name, draft)
            assertEquals("ready", repository.sessions.value.single().status)
            assertNotSame(before, connection(id))
            evidence("conversation-reconnected-first-selection")
        }
    }

    private suspend fun fixture(filesPage: Boolean = false, large: Boolean = false, block: suspend (MainActivity, String, String) -> Unit) {
        context.getSharedPreferences("terminal_display", android.content.Context.MODE_PRIVATE).edit()
            .putBoolean("connection_onboarding_completed", true).putBoolean("compact_input_default_v1", true)
            .putBoolean("direct_input", false).commit()
        val activity = launch()
        val (document, name) = document(large)
        var id = ""
        try {
            instrumentation.runOnMainSync {
                repository.closeAll()
                id = repository.ssh(host, "pebrel-test-only".toCharArray())
            }
            await("initial SSH ready") { repository.sessions.value.singleOrNull()?.status == "ready" }
            await("SSH session is present on Home") {
                device.hasObject(By.text(repository.sessions.value.single().title))
            }
            device.findObject(By.text(repository.sessions.value.single().title)).click()
            if (filesPage) clickDescription(R.string.sftp_title)
            else assertNotNull(device.wait(Until.findObject(By.desc(label(R.string.composer_tools))), 5_000))
            instrumentation.waitForIdleSync()
            block(activity, id, name)
        } catch (failure: Throwable) {
            runCatching { evidence("failure-${System.nanoTime()}") }
            throw failure
        } finally {
            instrumentation.runOnMainSync { repository.closeAll(); activity.finish() }
            context.contentResolver.delete(document, null, null)
        }
    }

    @Test fun shortBackgroundAndFirstPickerUploadKeepTheSameSshSession() = runBlocking {
        fixture { _, id, name ->
            val original = repository.sessions.value.single().terminal
            device.pressHome()
            delay(1_000)
            context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP))
            await("resume kept ready session") { repository.sessions.value.single().status == "ready" }
            delay(1_000)
            assertSame(original, repository.sessions.value.single().terminal)
            clickDescription(R.string.composer_tools)
            clickText(R.string.composer_attach)
            await("DocumentsUI opened") { device.currentPackageName?.contains("documentsui") == true }
            delay(1_000)
            evidence("picker-open")
            selectDocument(name)
            await("first selection inserted path") { !repository.drafts.value[id].isNullOrEmpty() }
            assertSame(original, repository.sessions.value.single().terminal)
            val path = repository.drafts.value[id]!!.trim().removeSurrounding("'")
            val content = repository.sessions.value.single().files!!.preview(path)
            assertEquals("first picker upload\n", content.bytes.toString(Charsets.UTF_8))
            evidence("first-upload-complete")
            val draft = repository.drafts.value[id]
            clickDescription(R.string.composer_tools)
            clickText(R.string.composer_attach)
            device.pressBack()
            await("cancelled picker returned") { device.currentPackageName == context.packageName }
            assertEquals(draft, repository.drafts.value[id])
            assertSame(original, repository.sessions.value.single().terminal)
            evidence("picker-cancelled")
        }
    }

    @Test fun aSocketLostInsideThePickerKeepsItsFirstSelectedDocument() = runBlocking {
        fixture { _, id, name ->
            val original = repository.sessions.value.single().terminal
            val owner = repository.sessions.value.single().files
            clickDescription(R.string.composer_tools)
            clickText(R.string.composer_attach)
            await("DocumentsUI opened") { device.currentPackageName?.contains("documentsui") == true }
            // Close the test-owned live socket, so production completion/retry callbacks run.
            val connection = connection(id)
            withContext(Dispatchers.IO) { connection.close() }
            await("new SSH transport recovered while picker open") {
                repository.sessions.value.single().let { it.terminal !== original && it.status == "ready" }
            }
            assertSame(owner, repository.sessions.value.single().files)
            selectDocument(name)
            await("first document after real socket loss") { !repository.drafts.value[id].isNullOrEmpty() }
            val path = repository.drafts.value[id]!!.trim().removeSurrounding("'")
            assertEquals("first picker upload\n", owner!!.preview(path).bytes.toString(Charsets.UTF_8))
            evidence("picker-reconnect-upload-complete")
        }
    }

    @Test fun cancellingTheNativeAttachmentProgressKeepsTheSshShellUsable() = runBlocking {
        fixture(large = true) { _, id, name ->
            val original = repository.sessions.value.single().terminal
            clickDescription(R.string.composer_tools)
            clickText(R.string.composer_attach)
            selectDocument(name)
            assertNotNull(device.wait(Until.findObject(By.text(label(R.string.attachment_uploading))), 5_000))
            clickText(R.string.cancel)
            assertTrue(device.wait(Until.gone(By.text(label(R.string.attachment_uploading))), 15_000))
            assertTrue(repository.drafts.value[id].isNullOrEmpty())
            assertSame(original, repository.sessions.value.single().terminal)
            assertEquals("ready", repository.sessions.value.single().status)
            assertTrue(repository.sessions.value.single().files!!.stat(".").directory)
            evidence("upload-cancelled-shell-usable")
        }
    }

    @Test fun filesPickerUploadAndCancellationKeepTheSshShellAlive() = runBlocking {
        fixture(filesPage = true) { _, _, name ->
            val original = repository.sessions.value.single().terminal
            clickDescription(R.string.sftp_add)
            clickText(R.string.sftp_upload)
            selectDocument(name)
            clickText(R.string.sftp_confirm)
            val files = repository.sessions.value.single().files!!
            await("files upload completed") { device.hasObject(By.text(name)) }
            assertEquals("first picker upload\n", files.preview(name).bytes.toString(Charsets.UTF_8))
            assertSame(original, repository.sessions.value.single().terminal)
            clickDescription(R.string.sftp_add)
            clickText(R.string.sftp_upload)
            device.pressBack()
            await("files picker cancelled") { device.currentPackageName == context.packageName }
            assertSame(original, repository.sessions.value.single().terminal)
            evidence("files-upload-and-cancel")
            files.remove(files.stat(name))
        }
    }
}
