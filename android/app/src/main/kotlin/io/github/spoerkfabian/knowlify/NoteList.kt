package io.github.spoerkfabian.knowlify

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.spoerkfabian.knowlify.core.NoteInfo
import java.text.DateFormat
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** The name of a note made at [time]; works as a file name everywhere. */
fun newNoteName(time: Date): String = SimpleDateFormat("yyyy-MM-dd HH.mm", Locale.ROOT).format(time)

/** All pen notes, newest first. */
@Composable
fun NoteListScreen(desk: Desk, dark: Boolean, onDark: (Boolean) -> Unit) {
    Column(Modifier.safeDrawingPadding().padding(horizontal = 24.dp)) {
        Row(
            Modifier.fillMaxWidth().padding(vertical = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                stringResource(R.string.notes),
                Modifier.weight(1f),
                style = MaterialTheme.typography.headlineMedium,
            )
            FilterChip(dark, { onDark(!dark) }, { Text(stringResource(R.string.dark)) })
            Button(onClick = { desk.create(newNoteName(Date())) }, enabled = !desk.isBusy) {
                Text(stringResource(R.string.new_note))
            }
        }
        desk.problem?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        val list = desk.list
        when {
            list == null -> Text(stringResource(R.string.please_wait))
            list.notes.isEmpty() -> Text(stringResource(R.string.no_notes))
        }
        if (list != null && list.unreadable > 0u) {
            Text(
                stringResource(R.string.unreadable, list.unreadable.toInt()),
                color = MaterialTheme.colorScheme.error,
            )
        }
        LazyColumn {
            items(list?.notes.orEmpty(), key = { it.path }) { note ->
                NoteRow(note) { desk.open(note.path) }
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun NoteRow(note: NoteInfo, onClick: () -> Unit) {
    Column(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 14.dp)) {
        Text(note.title, style = MaterialTheme.typography.titleMedium)
        val changed = DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(note.modified))
        Text(
            listOf(changed, note.folder).filter { it.isNotEmpty() }.joinToString("   "),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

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
