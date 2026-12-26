package io.github.spoerkfabian.knowlify

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

/** Explains why the app needs access to files, and asks for it. */
@Composable
fun AccessScreen(onAsk: () -> Unit) {
    Column(
        Modifier.safeDrawingPadding().padding(32.dp).widthIn(max = 560.dp),
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        Text(stringResource(R.string.access_title), style = MaterialTheme.typography.headlineMedium)
        Text(stringResource(R.string.access_text), style = MaterialTheme.typography.bodyLarge)
        Button(onClick = onAsk) { Text(stringResource(R.string.access_button)) }
    }
}

/** While the folder is opened, or if that failed. */
@Composable
fun StartScreen(desk: Desk, onRetry: () -> Unit) {
    Column(
        Modifier.safeDrawingPadding().padding(32.dp),
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        Text(desk.problem ?: stringResource(R.string.please_wait))
        if (desk.problem != null) Button(onClick = onRetry) { Text(stringResource(R.string.try_again)) }
    }
}
