package io.github.kuddev.pebrel.mobile.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import io.github.kuddev.pebrel.mobile.R
import io.github.kuddev.pebrel.mobile.connection.*
import io.github.kuddev.pebrel.mobile.session.LocalSession
import io.github.kuddev.pebrel.mobile.session.SessionRepository
import io.github.kuddev.pebrel.ssh.NativeSshException
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first

data class TerminalAttachmentAction(val pick: () -> Unit, val busy: Boolean)

/** Selection and transfer belong to the tab; replacing its SSH transport keeps the pending document. */
@Composable
fun rememberTerminalAttachmentAction(session: LocalSession, repository: SessionRepository,
                                     onCompose: () -> Unit): TerminalAttachmentAction {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val owner = session.files ?: session.terminal
    val target = remember(session.id, owner) { Any() }
    var selectedFor by remember { mutableStateOf<Any?>(null) }
    var busy by remember(target) { mutableStateOf(false) }
    var job by remember(target) { mutableStateOf<Job?>(null) }
    var failure by remember(target) { mutableStateOf<Int?>(null) }
    var uninsertedPath by remember(target) { mutableStateOf<String?>(null) }
    val currentTarget by rememberUpdatedState(target)
    val compose by rememberUpdatedState(onCompose)
    DisposableEffect(target) {
        onDispose { job?.cancel() }
    }

    fun start(uri: Uri) {
        if (busy) return
        val sessionId = session.id
        busy = true
        failure = null
        job = scope.launch {
            try {
                // A picker result can arrive while the same tab is reconnecting. Keep the URI
                // until its transfer owner is ready; closing or switching the tab cancels it.
                val ready = withTimeout(5 * 60_000L) {
                    repository.sessions.first { sessions ->
                        val current = sessions.find { it.id == sessionId }
                        current == null || (current.files ?: current.terminal) !== owner ||
                            current.status !in setOf("connecting", "reconnecting")
                    }.find { it.id == sessionId }
                }
                if (currentTarget !== target || ready == null || (ready.files ?: ready.terminal) !== owner) return@launch
                if (ready.status != "ready") throw NativeSshException("CLOSED")
                val path = if (ready.host == null) TerminalAttachments.importLocal(context, uri)
                    else TerminalAttachments.uploadSsh(context, uri, checkNotNull(ready.files))
                ensureActive()
                if (currentTarget !== target || repository.sessions.value.none {
                    it.id == sessionId && (it.files ?: it.terminal) === owner
                }) return@launch
                val quoted = "'" + path.replace("'", "'\\''") + "'"
                val previous = repository.drafts.value[sessionId].orEmpty()
                val next = previous + (if (previous.isNotEmpty() && !previous.last().isWhitespace()) " " else "") + quoted + " "
                if (next.length > 8192) uninsertedPath = path
                else {
                    repository.setDraft(sessionId, next)
                    compose()
                    Toast.makeText(context, R.string.attachment_added, Toast.LENGTH_SHORT).show()
                }
            } catch (_: TimeoutCancellationException) { failure = R.string.ssh_error_timeout }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (error: Exception) { failure = attachmentErrorText(error) }
            finally {
                busy = false
            }
        }
    }

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val belongsTo = selectedFor
        selectedFor = null
        if (uri != null && belongsTo === target) start(uri)
    }
    if (busy) AlertDialog(onDismissRequest = { job?.cancel() },
        title = { Text(stringResource(if (session.host == null) R.string.attachment_importing else R.string.attachment_uploading)) },
        text = { LinearProgressIndicator(Modifier.fillMaxWidth()) },
        confirmButton = { TextButton({ job?.cancel() }) { Text(stringResource(R.string.cancel)) } })
    failure?.let { message -> AlertDialog(onDismissRequest = { failure = null },
        title = { Text(stringResource(R.string.attachment_failed)) }, text = { Text(stringResource(message)) },
        confirmButton = { TextButton({ failure = null }) { Text(stringResource(R.string.close)) } }) }
    uninsertedPath?.let { path -> AlertDialog(onDismissRequest = { uninsertedPath = null },
        title = { Text(stringResource(R.string.attachment_draft_full)) },
        text = { SelectionContainer { Text(path, fontFamily = LocalTerminalFont.current) } },
        confirmButton = { TextButton({
            context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Pebrel", path))
            uninsertedPath = null
        }) { Text(stringResource(R.string.attachment_copy_path)) } },
        dismissButton = { TextButton({ uninsertedPath = null }) { Text(stringResource(R.string.close)) } }) }
    return TerminalAttachmentAction(pick = {
        if (!busy && session.status == "ready") {
            selectedFor = target
            runCatching { picker.launch(arrayOf("*/*")) }.onFailure { selectedFor = null; failure = R.string.attachment_unreadable }
        }
    }, busy = busy)
}

private fun attachmentErrorText(error: Exception): Int = when (error) {
    is AttachmentException -> error.sshFailure?.let(::attachmentSshErrorText) ?: when (error.code) {
        AttachmentError.TOO_LARGE -> R.string.attachment_too_large
        AttachmentError.UNREADABLE -> R.string.attachment_unreadable
        AttachmentError.STORAGE -> R.string.attachment_storage
        else -> R.string.attachment_transfer_failed
    }
    else -> attachmentSshErrorText(classifySshFailure(error))
}

private fun attachmentSshErrorText(kind: SshFailureKind): Int = when (kind) {
    SshFailureKind.AUTH -> R.string.ssh_error_auth
    SshFailureKind.KEY -> R.string.ssh_error_key
    SshFailureKind.HOST_KEY_CHANGED -> R.string.ssh_error_host_key
    SshFailureKind.TRUST_REJECTED -> R.string.ssh_error_trust
    SshFailureKind.TIMEOUT -> R.string.ssh_error_timeout
    else -> R.string.attachment_transfer_failed
}
