package io.github.spoerkfabian.knowlify

/** Everything written so far, with undo and redo. [T] is one stroke. */
class Sheet<T : Any> {
    private sealed interface Step<T> {
        class Added<T>(val items: List<T>) : Step<T>

        /** Removed items with the places they had, in ascending order. */
        class Removed<T>(val items: List<IndexedValue<T>>) : Step<T>
    }

    private val content = mutableListOf<T>()
    private val done = ArrayDeque<Step<T>>()
    private val undone = ArrayDeque<Step<T>>()

    /** The strokes from bottom to top. */
    val items: List<T> get() = content
    val canUndo: Boolean get() = done.isNotEmpty()
    val canRedo: Boolean get() = undone.isNotEmpty()

    fun add(items: List<T>) {
        if (items.isNotEmpty()) perform(Step.Added(items))
    }

    fun remove(items: Set<T>) {
        val found = content.withIndex().filter { it.value in items }
        if (found.isNotEmpty()) perform(Step.Removed(found))
    }

    fun undo() {
        val step = done.removeLastOrNull() ?: return
        when (step) {
            is Step.Added -> repeat(step.items.size) { content.removeAt(content.lastIndex) }
            is Step.Removed -> step.items.forEach { content.add(it.index, it.value) }
        }
        undone.addLast(step)
    }

    fun redo() {
        val step = undone.removeLastOrNull() ?: return
        apply(step)
        done.addLast(step)
    }

    private fun perform(step: Step<T>) {
        apply(step)
        done.addLast(step)
        undone.clear()
    }

    private fun apply(step: Step<T>) {
        when (step) {
            is Step.Added -> content.addAll(step.items)
            is Step.Removed -> step.items.asReversed().forEach { content.removeAt(it.index) }
        }
    }
}
