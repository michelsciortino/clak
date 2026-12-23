package dev.clak.kit

import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.net.Socket
import java.nio.file.Files

/** Against the real hub: `CLAK_DAEMON` is the path of `clak-daemon`, built on this computer. */
class WebSocketTest {
    private fun withHub(test: (port: Int, token: String) -> Unit) {
        val daemon = System.getenv("CLAK_DAEMON")
        assumeTrue("CLAK_DAEMON isn't set", daemon != null)
        val home = Files.createTempDirectory("clak-kit").toFile()
        val process = ProcessBuilder(daemon, "--bypass-permissions")
            .apply { environment()["CLAK_HOME"] = home.path }
            .redirectErrorStream(true)
            .redirectOutput(File(home, "log"))
            .start()
        try {
            val lockfile = File(home, "daemon.json")
            for (attempt in 1..100) if (!lockfile.exists()) Thread.sleep(50)
            val text = lockfile.readText()
            fun field(name: String) = Regex(""""$name":\s*"?([^",\s]+)""").find(text)!!.groupValues[1]
            test(field("ws_port").toInt(), field("token"))
        } finally {
            process.destroy()
            process.waitFor()
            home.deleteRecursively()
        }
    }

    private fun register(token: String, description: String) =
        """{"type":"register","protocol":1,"token":"$token","resource":{"app":"Kit","title":"Prova è 🦊",""" +
            """"instance_id":"1"},"tools":[{"name":"one","description":"$description","input_schema":{"type":"object"}}]}"""

    @Test
    fun registersWithTheHub() = withHub { port, token ->
        // Each way of writing a frame's length: up to 125 bytes, up to 65535, longer.
        for (size in listOf(1, 1_000, 70_000)) {
            Socket("127.0.0.1", port).use {
                val socket = WebSocket(it.getInputStream(), it.getOutputStream())
                socket.send(register(token, "x".repeat(size)))
                val answer = socket.receive()!!
                assertTrue(answer, answer.contains("\"registered\""))
                socket.close()
                while (socket.receive() != null) Unit
            }
        }
    }

    @Test
    fun aWrongTokenClosesTheConnection() = withHub { port, _ ->
        Socket("127.0.0.1", port).use {
            val socket = WebSocket(it.getInputStream(), it.getOutputStream())
            socket.send(register("wrong", "x"))
            assertTrue(socket.receive()!!.contains("invalid token"))
            assertNull(socket.receive())
        }
    }
}
