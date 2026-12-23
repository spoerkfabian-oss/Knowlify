package io.github.spoerkfabian.knowlify

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SheetTest {
    @Test
    fun erasedStrokesComeBackInTheirOldPlace() {
        val sheet = Sheet<String>()
        sheet.add(listOf("a", "b"))
        sheet.add(listOf("c"))
        sheet.remove(setOf("a", "c"))
        assertEquals(listOf("b"), sheet.items)
        sheet.undo()
        assertEquals(listOf("a", "b", "c"), sheet.items)
        sheet.undo()
        assertEquals(listOf("a", "b"), sheet.items)
        sheet.redo()
        sheet.redo()
        assertEquals(listOf("b"), sheet.items)
        assertFalse(sheet.canRedo)
    }

    @Test
    fun writingAfterUndoForgetsWhatWasUndone() {
        val sheet = Sheet<String>()
        sheet.add(listOf("a"))
        sheet.undo()
        assertTrue(sheet.canRedo)
        sheet.add(listOf("b"))
        assertFalse(sheet.canRedo)
        assertEquals(listOf("b"), sheet.items)
    }

    @Test
    fun nothingChangedIsNoStep() {
        val sheet = Sheet<String>()
        sheet.add(emptyList())
        sheet.remove(setOf("x"))
        sheet.undo()
        sheet.redo()
        assertFalse(sheet.canUndo || sheet.canRedo)
    }
}
