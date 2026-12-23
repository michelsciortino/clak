package mcp.android

import org.json.JSONArray
import org.json.JSONObject
import java.io.InputStream
import java.io.OutputStream
import java.util.concurrent.Executors

/**
 * An MCP server: its tools, and the protocol, one JSON message per line as over stdio. It knows
 * nothing of who is on the other end.
 */
class McpServer(private val name: String, private val version: String, private val instructions: String? = null) {
    private class Tool(val description: String, val schema: JSONObject, val readOnly: Boolean, val run: (JSONObject) -> Any)

    private val tools = LinkedHashMap<String, Tool>()

    /**
     * Declares a tool. [schema] is the JSON Schema of its arguments. [run] returns text, or a
     * [JSONArray] of MCP content blocks (an image); what it throws is told to the client. It is
     * called on a thread of the connection's, one call at a time.
     */
    fun tool(
        name: String,
        description: String,
        schema: JSONObject = JSONObject("""{"type": "object"}"""),
        readOnly: Boolean = false,
        run: (JSONObject) -> Any,
    ) {
        tools[name] = Tool(description, schema, readOnly, run)
    }

    /** Speaks with one client, until it goes away. Blocks. */
    fun serve(input: InputStream, output: OutputStream) {
        val worker = Executors.newSingleThreadExecutor()
        val writer = output.writer()
        fun say(message: JSONObject) = synchronized(writer) {
            // The client has gone: there is no one to tell.
            runCatching {
                writer.write("$message\n")
                writer.flush()
            }
        }
        runCatching {
            input.bufferedReader().forEachLine { line ->
                val message = runCatching { JSONObject(line) }.getOrNull() ?: return@forEachLine
                // Without an id it is a notification; without a method, an answer to nothing.
                val id = message.opt("id") ?: return@forEachLine
                val parameters = message.optJSONObject("params") ?: JSONObject()
                val reply = { what: String, value: JSONObject ->
                    say(JSONObject().put("jsonrpc", "2.0").put("id", id).put(what, value))
                }
                when (message.optString("method")) {
                    "" -> Unit
                    "initialize" -> reply("result", hello(parameters.optString("protocolVersion")))
                    "ping" -> reply("result", JSONObject())
                    "tools/list" -> reply("result", list())
                    // Apart: a long one must not keep a ping waiting.
                    "tools/call" -> worker.execute { reply("result", call(parameters)) }
                    else -> reply("error", JSONObject().put("code", -32601).put("message", "Method not found"))
                }
            }
        }
        worker.shutdownNow()
    }

    private fun hello(asked: String) = JSONObject()
        .put("protocolVersion", if (asked in VERSIONS) asked else VERSIONS.first())
        .put("capabilities", JSONObject().put("tools", JSONObject()))
        .put("serverInfo", JSONObject().put("name", name).put("version", version))
        .also { if (instructions != null) it.put("instructions", instructions) }

    private fun list() = JSONObject().put(
        "tools",
        JSONArray(
            tools.map { (name, tool) ->
                JSONObject().put("name", name).put("description", tool.description).put("inputSchema", tool.schema)
                    .also { if (tool.readOnly) it.put("annotations", JSONObject().put("readOnlyHint", true)) }
            },
        ),
    )

    private fun call(parameters: JSONObject): JSONObject {
        val tool = tools[parameters.optString("name")]
        val done = runCatching { requireNotNull(tool) { "No such tool" }.run(parameters.optJSONObject("arguments") ?: JSONObject()) }
        val content = done.getOrElse { it.message ?: it.toString() }
        val blocks = content as? JSONArray
            ?: JSONArray().put(JSONObject().put("type", "text").put("text", content.toString()))
        return JSONObject().put("content", blocks).put("isError", done.isFailure)
    }

    private companion object {
        /** The newest first. */
        val VERSIONS = listOf("2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05")
    }
}
