package io.github.spoerkfabian.knowlify

import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import org.junit.Assert.assertEquals
import org.junit.Test

/** Texts are written with `|` for the cursor, `o` and `x` for an open and a ticked box. */
class TextDialogTest {
    private fun value(text: String): TextFieldValue {
        val boxes = text.replace('o', OPEN_BOX).replace('x', TICKED_BOX)
        return TextFieldValue(boxes.replace("|", ""), TextRange(boxes.indexOf('|')))
    }

    private fun shown(value: TextFieldValue) = value.text.replaceRange(value.selection.start, value.selection.start, "|")
        .replace(OPEN_BOX, 'o').replace(TICKED_BOX, 'x')

    private fun afterEnter(before: String): String {
        val old = value(before)
        val at = old.selection.start
        return shown(continueList(old, TextFieldValue(old.text.replaceRange(at, at, "\n"), TextRange(at + 1))))
    }

    @Test
    fun aCheckListGoesOnByItself() {
        assertEquals("o a\no |", afterEnter("o a|"))
        assertEquals("x a\no |b", afterEnter("x a|b"))
        assertEquals("a\n|", afterEnter("a|"))
        assertEquals("o a\n|", afterEnter("o a\no |"))
        val old = value("o a|")
        assertEquals("typing and pasting change nothing", "o ab|", shown(continueList(old, value("o ab|"))))
    }

    @Test
    fun aBoxIsPutInFrontOfTheLineAndTakenAway() {
        assertEquals("o |", shown(toggleBox(value("|"))))
        assertEquals("a\no b|", shown(toggleBox(value("a\nb|"))))
        assertEquals("a\nb|", shown(toggleBox(value("a\no b|"))))
        assertEquals("|b", shown(toggleBox(value("|x b"))))
    }

    @Test
    fun textStandsOnTheLines() {
        assertEquals(840u, textStyle(TextSize.MEDIUM, 840u).line)
        assertEquals(1680u, textStyle(TextSize.LARGE, 840u).line)
        assertEquals(1000u, textStyle(TextSize.MEDIUM, 500u).line)
        assertEquals(null, textStyle(TextSize.SMALL, 0u).line)
    }
}
