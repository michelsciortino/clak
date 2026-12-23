# MCP for Android apps

Offers an app's commands to the MCP clients on the same phone that the user lets in. The app
doesn't need to know which they are. The whole guide:
[Connecting an Android app](../../docs/android-apps.md). How it works: [docs/android-mcp.md](../../docs/android-mcp.md).

1. Extend `McpService` and declare the tools:

   ```kotlin
   class NoteService : McpService() {
       override val server by lazy {
           McpServer("Notes", "1").apply {
               tool("read_note", "Returns the note.", readOnly = true) { note.text }
           }
       }
   }
   ```

2. Declare the service in the manifest:

   ```xml
   <service android:name=".NoteService" android:exported="true">
       <intent-filter>
           <action android:name="mcp.android.SERVER" />
       </intent-filter>
   </service>
   ```

3. Let the user take a yes back, with `Clients`.

The question to the user is in the library. A complete example is in [android/sample](../sample).
