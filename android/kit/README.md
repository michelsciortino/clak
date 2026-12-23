# Clak's library for Android apps

Connects an app to Clak on the same phone, when its user asks, and offers its commands to the
agents:

```kotlin
val clak = ClakProgram(context, name = "Notes", title = "Shopping") { state -> show(state) }
clak.command("read", "The whole text of the note.") { note.text }
clak.connect()
```

The guide: [Connecting an Android app](../../docs/android-apps.md#connect-to-clak). A complete example is in
[android/notes](../notes). An app that shouldn't know about Clak offers MCP instead, with
[android/mcp](../mcp).
