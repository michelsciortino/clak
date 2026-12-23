package mcp.android

import android.app.Activity
import android.app.AlertDialog
import android.os.Bundle

/**
 * «Let this app use the commands of that one?». Who asks starts it for a result, so the system
 * says which app it is; `RESULT_OK` is a yes, kept until the user takes it back.
 */
class AuthorizeActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setResult(RESULT_CANCELED)
        val caller = callingActivity?.packageName
        val clients = Clients(this)
        if (caller == null || clients.allowed(caller)) {
            if (caller != null) setResult(RESULT_OK)
            finish()
            return
        }
        val label = runCatching {
            packageManager.getApplicationLabel(packageManager.getApplicationInfo(caller, 0)).toString()
        }.getOrDefault(caller)
        AlertDialog.Builder(this)
            .setTitle(getString(R.string.mcp_question, label, applicationInfo.loadLabel(packageManager)))
            .setMessage(getString(R.string.mcp_detail, label, caller))
            .setPositiveButton(R.string.mcp_allow) { _, _ ->
                clients.allow(caller)
                if (clients.allowed(caller)) setResult(RESULT_OK)
            }
            .setNegativeButton(R.string.mcp_deny, null)
            .setOnDismissListener { finish() }
            .show()
            // Nothing may be drawn over the question.
            .getButton(AlertDialog.BUTTON_POSITIVE).filterTouchesWhenObscured = true
    }
}
