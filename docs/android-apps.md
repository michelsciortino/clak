# Connecting an Android app

An app can offer its commands to AI agents through Clak on the phone. There are two ways, as on a
computer, and each has a small Kotlin library and an example to start from.

| | Offer MCP | Connect to Clak |
| --- | --- | --- |
| Who begins | The user, who adds the app in Clak | The app, with a *Connect to Clak* button |
| What the app knows of Clak | Nothing: any MCP client on the phone can use it | Its protocol, through the library |
| Agents find it | Always, once added: Android starts the app when Clak needs it | While it is running and connected |
| A name for what is open | No | Yes: the title of the document |
| Library | [`android/mcp`](../android/mcp) | [`android/kit`](../android/kit) |
| Example | [`android/sample`](../android/sample) | [`android/notes`](../android/notes) |

**Offer MCP, unless you have a reason not to.** Connect to Clak when what agents work on is what the
user has open now, and it should be up to them, each time, to share it.

Both libraries need Android 10 or later and have no dependencies. Clak on Android is a prototype, and
they may still change.

## Add the library

They aren't on Maven yet. Copy the folder, `android/mcp` or `android/kit`, next to your app's module,
then:

```kotlin
// settings.gradle.kts
include(":mcp")

// app/build.gradle.kts
dependencies {
    implementation(project(":mcp"))
}
```

They are written for version 9 of Android's Gradle plugin, which compiles Kotlin by itself.

## Offer MCP

### 1. Declare the commands

```kotlin
class NoteService : McpService() {
    private val note by lazy { Note(this) }

    override val server by lazy {
        McpServer("Notes", "1", instructions = "Read the note before adding to it.").apply {
            tool("read_note", "Returns the note.", readOnly = true) { note.text }
            tool(
                "add_line",
                "Adds a line at the end of the note.",
                JSONObject(
                    """{"type": "object", "required": ["line"],
                        "properties": {"line": {"type": "string", "description": "The line to add."}}}""",
                ),
            ) { arguments ->
                note.add(arguments.getString("line"))
                "Added"
            }
        }
    }
}
```

Return text, or a `JSONArray` of MCP content blocks for a picture: `draw_note`, in the example, does.
What a command throws is told to the agent.

### 2. Declare the service

```xml
<service
    android:name=".NoteService"
    android:exported="true"
    tools:ignore="ExportedService">
    <intent-filter>
        <action android:name="mcp.android.SERVER" />
    </intent-filter>
</service>
```

It is open to every app, and that is all right: the library reads from the system who is calling, and
lets in only the apps the user said yes to. The question to the user is in the library too.

### 3. Let the user take a yes back

Show the apps let in, and a way to forget them:

```kotlin
val clients = Clients(context)
clients.packages          // Set<String>
clients.forget("dev.clak.android")
```

### 4. Try it

In Clak, on the phone: **Programs**, **Add a server**, then your app under **Apps on this phone**. Your
app asks whether to let Clak in. Then open it in Programs: each command has a **Run** button, and can
also be run as an agent would, with Clak's questions.

What passes between the two apps, for another client or without the library, is in
[MCP between Android apps](android-mcp.md).

An app that already has an MCP server on a port of the phone can be added too, **By address**. It is
the weaker way: any app can reach the port, and Android freezes your app in the background.

## Connect to Clak

### 1. Declare the commands, and connect when the user asks

```kotlin
class Notes : Application() {
    private lateinit var clak: ClakProgram

    override fun onCreate() {
        super.onCreate()
        clak = ClakProgram(this, name = "Notes", title = "Shopping") { state -> show(state) }
        clak.command("read", "The whole text of the note.") { onMain { text } }
    }
}

// The button
clak.connect()
```

`name` is your app's, always the same; `title` is what is open. Keep the `ClakProgram` in something
that lives as long as the document, not in an activity: Android makes that again when the phone turns.

A command returns text, or content as in the [protocol](protocol.md), section 7. Commands run one at a
time on a thread of their own, so go to the main thread for what belongs there: `onMain` is in the example.

The manifest needs nothing: what the library declares is added to yours.

### 2. Show the state

| State | What to say |
| --- | --- |
| `WAITING` | Waiting for permission in Clak: the question is there, or in its notification |
| `CONNECTED` | Connected |
| `DENIED` | Not allowed. Don't retry on your own |
| `UNAVAILABLE` | Clak isn't installed, or isn't running |
| `DISCONNECTED` | The connection is over: by you, or because Clak stopped |

### 3. Disconnect

Call `disconnect()` when the document closes or the user asks. While it is connected, Clak keeps your
app from being frozen, so don't stay connected for nothing.

### 4. Try it

Install Clak and the example, and press **Connect to Clak**. It then shows in Clak's **Programs**, under
**Apps with an extension**, with the same **Run** buttons.

A debug build of Clak is another app for Android. Name it while you test:

```kotlin
ClakProgram(this, "Notes", "Shopping", clak = "dev.clak.android.debug")
```

### What the library doesn't do yet

The protocol has more than `android/kit` offers: a title that changes while connected, `instructions`, a
command's `effect`, commands that come and go, `cancel`, and which agents are using the app. For another
title, disconnect and make another `ClakProgram`.

## Who may do what

- **Your app is known by its package and its certificate**, read from the system. An update keeps the
  user's yes; an app with the same name signed by somebody else doesn't get it. A debug build signed
  on another computer counts as somebody else.
- **Clak asks the user** for each agent, and for each command not approved. Your app doesn't handle it.
- **Check the arguments** as you would any that come from outside: agents make mistakes.

How to choose and describe the commands is the same as on a computer:
[Commands](extensions.md#commands) and [Results](extensions.md#results).
