package io.github.kuddev.pebrel.mobile.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.selection.toggleable
import androidx.compose.ui.semantics.Role
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.kuddev.pebrel.mobile.R
import io.github.kuddev.pebrel.mobile.connection.HostProfile
import io.github.kuddev.pebrel.mobile.connection.SshSessionMode
import io.github.kuddev.pebrel.mobile.connection.validRemoteSessionName
import io.github.kuddev.pebrel.mobile.connection.parseSshEndpoint
import io.github.kuddev.pebrel.mobile.connection.endpointLabel
import io.github.kuddev.pebrel.mobile.session.TrustRequest
import java.util.UUID

@Composable
fun HostForm(
    initial: HostProfile?,
    onCancel: () -> Unit,
    passwordSaved: Boolean,
    busy: Boolean,
    onClearPassword: () -> Unit,
    allowConnect: Boolean = true,
    onDelete: (() -> Unit)? = null,
    onSave: (HostProfile, CharArray?, Boolean, Boolean) -> Unit,
) {
    var name by rememberSaveable { mutableStateOf(initial?.name.orEmpty()) }
    var address by rememberSaveable { mutableStateOf(initial?.address.orEmpty()) }
    var user by rememberSaveable { mutableStateOf(initial?.user ?: "root") }
    var port by rememberSaveable { mutableStateOf((initial?.port ?: 22).toString()) }
    var icon by rememberSaveable { mutableStateOf(initial?.icon ?: "term") }
    var group by rememberSaveable { mutableStateOf(initial?.group ?: "development") }
    var sessionMode by rememberSaveable { mutableStateOf(initial?.sessionMode ?: SshSessionMode.SHELL) }
    var sessionName by rememberSaveable { mutableStateOf(initial?.sessionName.orEmpty()) }
    var password by remember { mutableStateOf("") }
    var passwordVisible by remember { mutableStateOf(false) }
    var iconPickerOpen by remember { mutableStateOf(false) }
    var auth by rememberSaveable { mutableStateOf(if (initial?.keyUri.isNullOrEmpty()) "auto" else "key") }
    var keyUri by rememberSaveable { mutableStateOf(initial?.keyUri.orEmpty()) }
    var keyName by rememberSaveable { mutableStateOf(initial?.keyName.orEmpty()) }
    var keyError by remember { mutableStateOf(false) }
    var picking by remember { mutableStateOf(false) }
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val colors = MaterialTheme.colorScheme
    val chooseKey = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            picking = true
            try {
                val chosenName = withContext(Dispatchers.IO) {
                    context.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
                        if (it.moveToFirst()) it.getString(0) else null
                    }.orEmpty()
                }
                keyUri = uri.toString(); keyName = chosenName.take(160); keyError = false
            } catch (cancelled: kotlinx.coroutines.CancellationException) { throw cancelled }
            catch (_: Exception) { keyError = true }
            finally { picking = false }
        }
    }
    val endpoint = runCatching { parseSshEndpoint(address, user) }.getOrNull()
    val originalEndpoint = initial?.let { runCatching { parseSshEndpoint(it.address, it.user) }.getOrNull() }
    val passwordIsSaved = passwordSaved && initial != null && originalEndpoint == endpoint &&
        initial.port == port.toIntOrNull() && initial.keyUri == if (auth == "key") keyUri else ""
    var rememberPassword by rememberSaveable(initial?.id) { mutableStateOf(passwordSaved || initial == null) }
    val valid = name.isNotBlank() && endpoint != null && (port.toIntOrNull() ?: 0) in 1..65535 &&
        (sessionMode == SshSessionMode.SHELL || validRemoteSessionName(sessionMode, sessionName)) &&
        (auth != "key" || keyUri.isNotEmpty()) && !picking
    fun profile() = HostProfile(initial?.id ?: UUID.randomUUID().toString(), name.trim(), checkNotNull(endpoint).address, port.toInt(), endpoint.user,
        icon = icon, group = group, sessionMode = sessionMode, sessionName = sessionName,
        keyUri = if (auth == "key") keyUri else "", keyName = if (auth == "key") keyName else "")
    fun submit(connect: Boolean) {
        val secret = password.takeIf { it.isNotEmpty() }?.toCharArray()
        onSave(profile(), secret, rememberPassword, connect)
    }
    val selectedIconLabel = hostIconLabel(resolveHostIcon(icon))
    ConnectionPageForm(
        title = stringResource(if (initial == null) R.string.add_ssh else R.string.edit_host),
        onClose = { if (!busy) onCancel() },
        trailing = {
            if (initial != null && onDelete != null) {
                TextButton(onClick = { if (!busy) onDelete() }, enabled = !busy) {
                    Text(stringResource(R.string.ssh_delete), color = colors.error, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                }
            }
        },
        footer = {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedButton(
                    onClick = { submit(false) },
                    enabled = valid && !busy,
                    modifier = Modifier.weight(1f).heightIn(min = 48.dp),
                    shape = RoundedCornerShape(14.dp),
                ) {
                    Text(stringResource(R.string.save), fontSize = 14.sp, fontWeight = FontWeight.Medium)
                }
                if (allowConnect) {
                    Button(
                        onClick = { submit(true) },
                        enabled = valid && !busy,
                        modifier = Modifier.weight(1.6f).heightIn(min = 48.dp),
                        shape = RoundedCornerShape(14.dp),
                    ) {
                        Text(stringResource(R.string.save_connect), fontSize = 14.sp, fontWeight = FontWeight.Medium)
                    }
                }
            }
        },
    ) {
        if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        FormSectionCard(
            title = stringResource(R.string.ssh_section_server),
            trailing = {
                Row(
                    Modifier.clip(RoundedCornerShape(8.dp))
                        .clickable(enabled = !busy) { iconPickerOpen = true }
                        .padding(horizontal = 6.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text(stringResource(R.string.ssh_icon_current, selectedIconLabel),
                        fontSize = 12.sp, color = colors.primary, fontWeight = FontWeight.Medium)
                    Glyph(R.drawable.ic_down, Modifier.size(10.dp), color = colors.primary)
                }
            },
        ) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                HostIconTrigger(icon, enabled = !busy) { iconPickerOpen = true }
                ConnectionField(name, { name = it }, R.string.host_name, Modifier.weight(1f),
                    placeholder = stringResource(R.string.ssh_name_placeholder), limit = 40,
                    showLabel = false, containerColor = colors.background)
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                ConnectionField(address, { value ->
                    address = value
                    if ('@' in value) runCatching { parseSshEndpoint(value, user) }.onSuccess {
                        address = it.address; user = it.user
                    }
                }, R.string.host_address, Modifier.weight(1f),
                    keyboard = KeyboardType.Uri, placeholder = stringResource(R.string.ssh_address_placeholder),
                    monospace = true, containerColor = colors.background)
                ConnectionField(port, { port = it }, R.string.port, Modifier.width(86.dp),
                    KeyboardType.Number, limit = 5, monospace = true, containerColor = colors.background)
            }
            ConnectionField(user, { user = it }, R.string.username, limit = 40,
                monospace = true, containerColor = colors.background)
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(stringResource(R.string.host_group), fontSize = 12.sp, lineHeight = 16.sp, color = colors.onSurfaceVariant)
                ConnectionSegments(
                    listOf("production" to stringResource(R.string.group_production),
                        "development" to stringResource(R.string.group_development)),
                    group, { group = it }, Modifier.fillMaxWidth().testTag("ssh-host-group"),
                )
            }
        }

        FormSectionCard(title = stringResource(R.string.authentication)) {
            ConnectionSegments(
                listOf("auto" to stringResource(R.string.auth_auto), "key" to stringResource(R.string.auth_key)),
                auth, { if (!busy && auth != it) { password = ""; passwordVisible = false; auth = it } },
                Modifier.fillMaxWidth().testTag("ssh-auth-mode"),
            )
            if (auth == "key") {
                OutlinedButton(
                    onClick = { chooseKey.launch(arrayOf("*/*")) },
                    enabled = !busy && !picking,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                    shape = RoundedCornerShape(12.dp),
                ) {
                    Text(keyName.ifBlank { stringResource(R.string.ssh_choose_key) }, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
                if (picking) LinearProgressIndicator(Modifier.fillMaxWidth())
                HelperText(stringResource(R.string.ssh_key_file_hint))
                if (keyError) Text(stringResource(R.string.ssh_key_access_failed), color = colors.error, fontSize = 12.sp)
            }
            ConnectionField(
                value = password,
                onChange = { password = it },
                label = if (auth == "key") R.string.ssh_key_passphrase else R.string.credential_password,
                keyboard = KeyboardType.Password,
                placeholder = if (passwordIsSaved) stringResource(R.string.password_saved_placeholder) else "",
                transformation = if (passwordVisible) VisualTransformation.None else PasswordVisualTransformation(),
                limit = 1024,
                containerColor = colors.background,
                trailingContent = {
                    IconButton(onClick = { passwordVisible = !passwordVisible }, modifier = Modifier.size(48.dp)) {
                        Icon(
                            painterResource(if (passwordVisible) R.drawable.ic_eye_off else R.drawable.ic_eye),
                            contentDescription = stringResource(if (passwordVisible) R.string.ssh_hide_password else R.string.ssh_show_password),
                            modifier = Modifier.size(18.dp),
                            tint = colors.onSurfaceVariant,
                        )
                    }
                },
            )
            HelperText(stringResource(if (auth == "key") R.string.ssh_key_passphrase_hint else R.string.ssh_password_optional_hint))
            HorizontalDivider(thickness = GlassHairline, color = glassPalette().hairline)
            Row(Modifier.fillMaxWidth().toggleable(rememberPassword, enabled = !busy, role = Role.Switch,
                onValueChange = { rememberPassword = it }), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(stringResource(if (auth == "key") R.string.ssh_save_passphrase else R.string.save_password),
                        fontSize = 14.sp, fontWeight = FontWeight.Medium)
                    HelperText(stringResource(
                        when {
                            auth == "key" && passwordIsSaved && rememberPassword -> R.string.ssh_passphrase_saved_hint
                            auth == "key" && rememberPassword -> R.string.ssh_passphrase_will_save_hint
                            auth == "key" -> R.string.ssh_passphrase_not_saved_hint
                            passwordIsSaved && rememberPassword -> R.string.password_saved_hint
                            rememberPassword -> R.string.password_will_save_hint
                            else -> R.string.password_not_saved_hint
                        },
                    ))
                }
                Switch(checked = rememberPassword, onCheckedChange = null, enabled = !busy)
            }
            if (passwordIsSaved) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    TextButton({
                        password = ""
                        onClearPassword()
                    }, enabled = !busy) {
                        Text(stringResource(if (auth == "key") R.string.ssh_clear_saved_passphrase else R.string.clear_saved_password),
                            fontSize = 12.sp, color = colors.error)
                    }
                }
            }
        }

        FormSectionCard(title = stringResource(R.string.ssh_session_mode_section)) {
            ConnectionSegments(
                SshSessionMode.entries.map { it.id to if (it == SshSessionMode.SHELL) "Shell" else it.id },
                sessionMode.id,
                { id -> sessionMode = SshSessionMode.entries.first { it.id == id } },
                Modifier.fillMaxWidth().testTag("ssh-session-mode"),
            )
            if (sessionMode == SshSessionMode.SHELL) {
                HelperText(stringResource(R.string.ssh_shell_mode_hint))
            } else {
                ConnectionField(sessionName, { sessionName = it }, R.string.ssh_persistent_session,
                    placeholder = "main", limit = 64, monospace = true, containerColor = colors.background)
                HelperText(stringResource(R.string.ssh_multiplexer_hint))
                if (!validRemoteSessionName(sessionMode, sessionName)) {
                    Text(stringResource(R.string.ssh_session_name_invalid), color = colors.error, fontSize = 12.sp)
                }
            }
        }
    }
    if (iconPickerOpen) {
        HostIconPickerSheet(
            selectedId = icon,
            onSelect = { icon = it; iconPickerOpen = false },
            onDismiss = { iconPickerOpen = false },
        )
    }
}

@Composable
fun LoginForm(host: HostProfile, onCancel: () -> Unit, passwordSaved: Boolean, busy: Boolean,
              onClearPassword: () -> Unit, attachmentLabel: String? = null,
              onConnect: (CharArray?, Boolean, Boolean, Boolean) -> Unit) {
    var password by remember { mutableStateOf("") }
    var rememberPassword by rememberSaveable(host.id) { mutableStateOf(true) }
    var desktop by remember { mutableStateOf(false) }
    var input by remember { mutableStateOf(false) }
    ConnectionForm(stringResource(R.string.connect), { if (!busy) onCancel() }) {
        if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(13.dp)) {
            HostSymbol(host.icon, Modifier.size(30.dp))
            Column {
                Text(host.name, fontSize = 16.sp)
                HelperText(host.endpointLabel, Modifier.padding(top = 6.dp))
            }
        }
        Spacer(Modifier.height(24.dp))
        if (host.keyUri.isNotEmpty()) HelperText(host.keyName.ifBlank { stringResource(R.string.auth_key) })
        ConnectionField(password, { password = it }, if (host.keyUri.isNotEmpty()) R.string.ssh_key_passphrase else R.string.password, keyboard = KeyboardType.Password,
            placeholder = if (passwordSaved) stringResource(R.string.password_saved_placeholder) else "",
            transformation = PasswordVisualTransformation(), limit = 1024)
        HelperText(stringResource(if (host.keyUri.isNotEmpty()) R.string.ssh_key_passphrase_hint else R.string.ssh_password_optional_hint))
        if (passwordSaved) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                HelperText(stringResource(if (host.keyUri.isNotEmpty()) R.string.ssh_passphrase_saved_status else R.string.password_saved_status), Modifier.weight(1f))
                TextButton(onClearPassword, enabled = !busy) { Text(stringResource(if (host.keyUri.isNotEmpty()) R.string.ssh_clear_saved_passphrase else R.string.clear_saved_password)) }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(rememberPassword, { rememberPassword = it }, enabled = !busy)
            Text(stringResource(if (host.keyUri.isNotEmpty()) R.string.ssh_save_passphrase else R.string.save_password), fontSize = 13.sp)
        }
        HelperText(stringResource(when {
            host.keyUri.isNotEmpty() && rememberPassword -> R.string.ssh_passphrase_will_save_hint
            host.keyUri.isNotEmpty() -> R.string.ssh_passphrase_not_saved_hint
            rememberPassword -> R.string.password_will_save_hint
            else -> R.string.password_not_saved_hint
        }))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(desktop, { desktop = it }, enabled = !busy && attachmentLabel == null)
            Text(stringResource(R.string.connect_pebrel), fontSize = 13.sp)
        }
        if (attachmentLabel != null) HelperText(stringResource(R.string.remote_attach_target, attachmentLabel))
        if (desktop) {
            HelperText(stringResource(R.string.desktop_setup_hint))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Checkbox(input, { input = it }, enabled = !busy)
                Text(stringResource(R.string.allow_input), fontSize = 13.sp)
            }
        }
        Spacer(Modifier.height(20.dp))
        ConnectionButton(stringResource(R.string.connect), enabled = !busy) {
            val secret = password.takeIf { it.isNotEmpty() }?.toCharArray()
            onConnect(secret, desktop, input, rememberPassword)
        }
    }
}

@Composable
fun HostTrustForm(request: TrustRequest, onAnswer: (Boolean) -> Unit) {
    AlertDialog(onDismissRequest = { onAnswer(false) }, title = { Text(stringResource(R.string.verify_host)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(request.host.name)
                HelperText("${request.host.address}:${request.host.port}")
                HelperText(stringResource(R.string.verify_hint))
                SelectionContainer {
                    Text(request.fingerprint, fontFamily = LocalTerminalFont.current, fontSize = 12.sp, lineHeight = 20.sp)
                }
            }
        }, confirmButton = { TextButton({ onAnswer(true) }) { Text(stringResource(R.string.trust_connect)) } },
        dismissButton = { TextButton({ onAnswer(false) }) { Text(stringResource(R.string.cancel)) } })
}
