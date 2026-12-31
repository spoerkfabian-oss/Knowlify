package io.github.spoerkfabian.knowlify

import androidx.ink.geometry.Box
import androidx.ink.strokes.Stroke
import io.github.spoerkfabian.knowlify.core.Copied
import io.github.spoerkfabian.knowlify.core.PageChange
import io.github.spoerkfabian.knowlify.core.PageInfo
import io.github.spoerkfabian.knowlify.core.PagePicture
import io.github.spoerkfabian.knowlify.core.PenNote
import io.github.spoerkfabian.knowlify.core.PenStroke
import io.github.spoerkfabian.knowlify.core.Replacement

/** Width of every page in page units. The page fits the screen's width at zoom 1. */
const val PAGE_WIDTH = 1000f

/** Space between two pages. */
private const val PAGE_GAP = 16f

/** Free space below the writing on a page without a fixed height, and its least height. */
private const val ENDLESS_REST = 700f
const val ENDLESS_HEIGHT = 1414f

private val ORDER = compareBy<Written>({ it.data.at }, { it.data.id })

/** A finished stroke. Compared by identity. */
class Written(val data: PenStroke, private val fileUnits: Float) {
    /** Drawn by the fast layer still, not by the page. */
    var isArriving = false

    /** In page units, in the colour it was written with. */
    val stroke: Stroke by lazy(LazyThreadSafetyMode.PUBLICATION) { data.toStroke(fileUnits) }

    private val onDark: Stroke by lazy(LazyThreadSafetyMode.NONE) {
        stroke.copy(stroke.brush.copyWithColorIntArgb(inkOnPaper(stroke.brush.colorIntArgb, darkPaper = true)))
    }

    /** Where it is on the page; null = nowhere. Known without asking the drawing library again. */
    val box: Box? by lazy(LazyThreadSafetyMode.PUBLICATION) { stroke.shape.computeBoundingBox() }

    /** Its lowest point. */
    val bottom: Float by lazy(LazyThreadSafetyMode.PUBLICATION) {
        (data.filePoints().maxOfOrNull { it.y } ?: 0) / fileUnits
    }

    /** Whether [other] looks the same. */
    fun isLike(other: PenStroke): Boolean =
        data.copy(points = other.points) == other && data.points.contentEquals(other.points)

    /** The stroke in the colour that suits the paper. */
    fun shown(darkPaper: Boolean): Stroke = if (darkPaper) onDark else stroke
}

/** A page of the open note. Places on it are in page units from its top left corner. */
class SheetPage(val info: PageInfo) {
    val id: String = info.id

    /** How many of the file's units (1/100 mm) make one page unit. */
    val fileUnits: Float = info.width.toFloat() / PAGE_WIDTH
    val paper: String = info.paper
    val spacing: Float = info.spacing.toFloat() / fileUnits
    val pictures: List<PagePicture> = info.pictures
    val texts: List<TextBlock> = info.texts.map { TextBlock(it, fileUnits) }

    /** A printed page stays white, or its dark letters could not be told from dark paper. */
    val isPrinted: Boolean = info.pictures.any { it.pdfPage != null }

    val isEmpty: Boolean get() = strokes.isEmpty() && texts.isEmpty() && pictures.isEmpty()

    /** From bottom to top. */
    val strokes = mutableListOf<Written>()

    private val fixedHeight = info.height?.let { it.toFloat() / fileUnits }

    val isEndless: Boolean get() = fixedHeight == null

    /** Down to where something is on the page. */
    var usedHeight = 0f
        private set

    /** Where the page begins below the first one's top. */
    var top = 0f
        private set
    var height = 0f
        private set

    fun place(top: Float) {
        this.top = top
        val textEnd = texts.maxOfOrNull { it.bottom } ?: 0f
        val pictureEnd = pictures.maxOfOrNull { coveredBy(it, this).bottom } ?: 0f
        val inkEnd = strokes.maxOfOrNull { it.bottom } ?: 0f
        usedHeight = maxOf(textEnd, pictureEnd, inkEnd)
        height = if (fixedHeight != null) {
            maxOf(fixedHeight, textEnd)
        } else {
            maxOf(ENDLESS_HEIGHT, usedHeight + ENDLESS_REST)
        }
    }
}

/**
 * The pages of an open note, ready to be drawn. The note itself, with undo and redo, is kept by the Rust
 * core; every change goes there first. Used on the main thread only, except for creating it.
 */
class Sheet(private val note: PenNote) {
    var pages: List<SheetPage> = emptyList()
        private set
    val canUndo: Boolean get() = note.canUndo()
    val canRedo: Boolean get() = note.canRedo()

    /** Height of all pages. */
    val height: Float get() = pages.lastOrNull()?.let { it.top + it.height } ?: 0f

    /** All strokes, page by page. */
    val items: List<Written> get() = pages.flatMap { it.strokes }

    init {
        reload()
    }

    /** Reads everything from the note, for example after another device's strokes were added. */
    fun reload() {
        val known = items.associateBy { it.data.id }
        val now = note.pages().map { SheetPage(it) }
        val byId = now.associateBy { it.id }
        for (data in note.strokes()) {
            val page = byId[data.page] ?: continue
            page.strokes += known[data.id]?.takeIf { it.isLike(data) } ?: Written(data, page.fileUnits)
        }
        pages = now
        placePages()
    }

    private fun placePages() {
        var top = 0f
        for (page in pages) {
            page.place(top)
            top += page.height + PAGE_GAP
        }
    }

    /** The page at [y], or the nearest one. */
    fun pageAt(y: Float): SheetPage? = pages.lastOrNull { it.top <= y } ?: pages.firstOrNull()

    /** Puts a stroke on top of its page, or of the first one if its page is gone. [stroke] needs no id. */
    fun add(stroke: PenStroke): Written {
        // Looked up only now: the pages may have been read anew since the stroke was begun.
        val page = pages.find { it.id == stroke.page } ?: pages.first()
        return addTo(page, stroke.copy(page = page.id))
    }

    private fun addTo(page: SheetPage, stroke: PenStroke): Written {
        val kept = note.add(stroke, System.currentTimeMillis())
        val written = Written(stroke.copy(id = kept.id, at = kept.at), page.fileUnits)
        page.strokes += written
        placePages()
        return written
    }

    /** Puts others in the place of strokes (none = erased); those of one page in one undo step. */
    fun replace(strokes: Map<Written, List<PenStroke>>) {
        for (page in pages) {
            val here = strokes.filterKeys { it in page.strokes }
            if (here.isNotEmpty()) change { replace(page.id, here.map { (old, new) -> Replacement(old.data.id, new) }) }
        }
    }

    /** Changes the note and shows what came of it. Returns the ids of what was touched and is there now. */
    fun change(change: PenNote.() -> PageChange): List<String> {
        val done = note.change()
        apply(done)
        return done.items
    }

    /** What a loop along [way] on the page takes: x and y of each of its points in turn. */
    fun itemsIn(page: SheetPage, way: List<Float>): List<String> =
        note.itemsIn(page.id, way.map { it * page.fileUnits })

    fun copy(page: SheetPage, items: List<String>): Copied = note.copy(page.id, items)

    fun undo() {
        apply(note.undo())
    }

    fun redo() {
        apply(note.redo())
    }

    private fun apply(change: PageChange) {
        if (change.isBig) {
            reload()
            return
        }
        // Changed strokes come back under the same id.
        val gone = change.removed.toSet() + change.added.map { it.id }
        for (page in pages) {
            if (gone.isNotEmpty()) page.strokes.removeAll { it.data.id in gone }
            val added = change.added.filter { it.page == page.id }
            if (added.isNotEmpty()) {
                page.strokes += added.map { Written(it, page.fileUnits) }
                page.strokes.sortWith(ORDER)
            }
        }
        placePages()
    }
}
