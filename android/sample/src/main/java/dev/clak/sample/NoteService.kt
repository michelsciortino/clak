package dev.clak.sample

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.util.Base64
import mcp.android.McpServer
import mcp.android.McpService
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream

/** The note's commands, for any MCP client on this phone that the user lets in. */
class NoteService : McpService() {
    private val note by lazy { Note(this) }

    override val server by lazy {
        McpServer(getString(R.string.app_name), "1").apply {
            tool("read_note", "Returns the note.", readOnly = true) { note.text }
            tool(
                "add_line",
                "Adds a line at the end of the note.",
                JSONObject(
                    """{"type": "object", "required": ["line"],
                        "properties": {"line": {"type": "string", "description": "The line to add."}}}""",
                ),
            ) { arguments ->
                val line = arguments.getString("line")
                note.text = if (note.text.isEmpty()) line else "${note.text}\n$line"
                "Added"
            }
            tool("draw_note", "Returns the note as a small picture.", readOnly = true) { draw(note.text) }
        }
    }

    private fun draw(text: String): JSONArray {
        val picture = Bitmap.createBitmap(480, 320, Bitmap.Config.ARGB_8888)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.BLACK
            textSize = 28f
        }
        with(Canvas(picture)) {
            drawColor(Color.WHITE)
            text.lines().take(8).forEachIndexed { row, line -> drawText(line, 24f, 48f + row * 36f, paint) }
        }
        val png = ByteArrayOutputStream().also { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
        val image = JSONObject().put("type", "image").put("mimeType", "image/png")
            .put("data", Base64.encodeToString(png.toByteArray(), Base64.NO_WRAP))
        return JSONArray().put(image)
    }
}
