package mcp.android

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.PipedInputStream
import java.io.PipedOutputStream
import java.util.concurrent.CountDownLatch

class McpServerTest {
    private val slow = CountDownLatch(1)
    private val server = McpServer("Notes", "1", "Read first.").apply {
        tool("read", "Reads.", readOnly = true) { "milk" }
        tool("add", "Adds.") { it.getString("line") }
        tool("draw", "Draws.") { JSONArray().put(JSONObject().put("type", "image").put("data", "AA==")) }
        tool("wait", "Waits.") { slow.await() }
    }

    /** One client, from its side. */
    private inner class Client {
        private val toServer = PipedOutputStream()
        private val fromServer = PipedInputStream()
        private val input = PipedInputStream(toServer)
        private val output = PipedOutputStream(fromServer)
        private val replies = fromServer.bufferedReader()
        val thread = Thread { server.serve(input, output) }.apply { start() }

        fun write(line: String) {
            toServer.write("$line\n".toByteArray())
            toServer.flush()
        }

        fun send(id: Int, method: String, params: String = "{}") =
            write("""{"jsonrpc":"2.0","id":$id,"method":"$method","params":$params}""")

        fun reply() = JSONObject(replies.readLine())

        fun ask(method: String, params: String = "{}"): JSONObject {
            send(1, method, params)
            return reply()
        }

        fun close() = toServer.close()
    }

    @Test
    fun aClientFindsAndRunsTheTools() {
        val client = Client()
        val hello = client.ask("initialize", """{"protocolVersion":"2025-06-18"}""").getJSONObject("result")
        assertEquals("2025-06-18", hello.getString("protocolVersion"))
        assertEquals("Read first.", hello.getString("instructions"))
        // Neither a notification nor what isn't JSON gets a reply.
        client.write("""{"jsonrpc":"2.0","method":"notifications/initialized"}""")
        client.write("not a message")

        val tools = client.ask("tools/list").getJSONObject("result").getJSONArray("tools")
        assertEquals(4, tools.length())
        assertTrue(tools.getJSONObject(0).getJSONObject("annotations").getBoolean("readOnlyHint"))
        assertFalse(tools.getJSONObject(1).has("annotations"))

        fun call(name: String, arguments: String = "{}") =
            client.ask("tools/call", """{"name":"$name","arguments":$arguments}""").getJSONObject("result")
        fun JSONObject.first() = getJSONArray("content").getJSONObject(0)
        assertEquals("milk", call("read").first().getString("text"))
        assertEquals("a \"b\"\nc", call("add", """{"line":"a \"b\"\nc"}""").first().getString("text"))
        assertEquals("image", call("draw").first().getString("type"))
        assertTrue("without its argument", call("add").getBoolean("isError"))
        assertTrue(call("nothing").getBoolean("isError"))
        assertEquals(-32601, client.ask("other").getJSONObject("error").getInt("code"))

        client.close()
        client.thread.join(5000)
        assertFalse(client.thread.isAlive)
    }

    @Test
    fun aLongToolDoesNotKeepAPingWaiting() {
        val client = Client()
        client.send(1, "tools/call", """{"name":"wait"}""")
        client.send(2, "ping")
        assertEquals(2, client.reply().getInt("id"))
        slow.countDown()
        assertEquals(1, client.reply().getInt("id"))
        client.close()
    }
}
