"""The readiness marker shared by the cleanup watcher and its owner.

The watcher writes this file after detaching and before its wait loop; the
owner accepts cleanup only when the file holds this exact content. Keeping the
constant in one module stops the writer and the checker from drifting apart.
"""

#: The exact marker the watcher writes and the owner accepts.
CLEANUP_READY_MARKER = "ready\n"
