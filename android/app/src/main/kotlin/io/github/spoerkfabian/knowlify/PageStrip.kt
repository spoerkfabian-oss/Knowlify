package io.github.spoerkfabian.knowlify

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

/** How long a page must stay as it is before its small picture is drawn anew. */
private const val CALM_MS = 600L

/** All pages small, to go to one of them. [revision] changes with every change of the note. */
@Composable
fun PageStrip(desk: Desk, open: OpenNote, revision: Int, dark: Boolean, onPage: (SheetPage) -> Unit) {
    val pages = remember(revision) { open.sheet.pages.map { it to it.strokes.toList() } }
    Surface(Modifier.width(250.dp).fillMaxHeight(), color = MaterialTheme.colorScheme.surfaceContainer) {
        Column {
            Text(
                stringResource(R.string.pages_count, pages.size),
                Modifier.padding(16.dp, 12.dp, 16.dp, 4.dp),
                style = MaterialTheme.typography.titleSmall,
            )
            LazyVerticalGrid(
                GridCells.Fixed(2),
                contentPadding = PaddingValues(12.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                itemsIndexed(pages, key = { _, (page) -> page.id }) { index, (page, strokes) ->
                    SmallPage(desk, open, page, strokes, index + 1, dark) { onPage(page) }
                }
            }
        }
    }
}

@Composable
private fun SmallPage(
    desk: Desk,
    open: OpenNote,
    page: SheetPage,
    strokes: List<Written>,
    number: Int,
    dark: Boolean,
    onClick: () -> Unit,
) {
    val picture by produceState<Bitmap?>(null, page.info, strokes, dark) {
        if (value != null) delay(CALM_MS)
        value = desk.pagePicture(open, page.info, strokes.map { it.data }, dark)
    }
    Column(Modifier.clickable(onClick = onClick), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.aspectRatio(1 / 1.414f).border(1.dp, MaterialTheme.colorScheme.outlineVariant)) {
            picture?.let {
                Image(it.asImageBitmap(), null, Modifier.fillMaxSize(), Alignment.TopCenter, ContentScale.Crop)
            }
        }
        Text("$number", style = MaterialTheme.typography.labelMedium)
    }
}
