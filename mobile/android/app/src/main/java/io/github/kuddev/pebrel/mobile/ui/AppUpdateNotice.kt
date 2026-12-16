package io.github.kuddev.pebrel.mobile.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.kuddev.pebrel.mobile.PebrelApplication
import io.github.kuddev.pebrel.mobile.R
import kotlinx.coroutines.launch

@Composable
internal fun AppUpdateNotice(manual: Boolean = false) {
    val context = LocalContext.current
    val updates = (context.applicationContext as PebrelApplication).updates
    val state by updates.state.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var openFailed by remember { mutableStateOf(false) }
    val release = state.release
    if (!manual && (release == null || state.dismissedVersion == release.version)) return
    Column(Modifier.fillMaxWidth().padding(horizontal = if (manual) 0.dp else 20.dp, vertical = 8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(if (release != null) stringResource(R.string.update_available, release.version)
                else stringResource(R.string.update_installed, updates.installedVersion), Modifier.weight(1f),
                style = MaterialTheme.typography.bodyMedium)
            if (!manual) GlyphButton(R.drawable.ic_close, stringResource(R.string.update_later), updates::dismiss)
        }
        if (release != null) TextButton({
            openFailed = runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(release.apkUrl))) }.isFailure
        }) { Text(stringResource(R.string.update_download)) }
        if (manual) TextButton({ scope.launch { updates.check(force = true) } }, enabled = !state.checking) {
            if (state.checking) CircularProgressIndicator(Modifier.size(16.dp).padding(end = 4.dp), strokeWidth = 2.dp)
            Text(stringResource(if (state.checking) R.string.update_checking else R.string.update_check))
        }
        if (manual && state.failed) HelperText(stringResource(R.string.update_failed))
        else if (manual && state.checked && release == null) HelperText(stringResource(R.string.update_no_newer))
        if (openFailed) Text(stringResource(R.string.reader_link_failed), color = MaterialTheme.colorScheme.error)
    }
}
