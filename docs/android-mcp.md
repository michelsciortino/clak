# MCP between Android apps (draft)

How an app on a phone offers an MCP server to the other apps on it, without a port, without
the internet, and without knowing who will use it. Clak is one client; nothing here is about
Clak. MCP has no transport of this kind, and the names below are ours: a proposal, to change
before anybody depends on them.

`android/mcp` is a library that does the server's part; `android/sample` uses it. How to use them, step
by step: [Connecting an Android app](android-apps.md).

## The server

1. A **service**, exported, with the action `mcp.android.SERVER`. Its label is the server's name.
   Clients find it with `PackageManager.queryIntentServices`.
2. An **activity**, exported, with the action `mcp.android.AUTHORIZE` and the default category.
   A client starts it for a result. It reads who is asking from `getCallingActivity()`, asks the
   user, and answers `RESULT_OK` for a yes. The yes is kept for that package signed with that
   certificate, and the app lets the user take it back.

## A connection

1. The client binds to the service, with `BIND_AUTO_CREATE`. While it is bound Android keeps
   the server awake, even if the user never opened it.
2. The service returns the binder of a `Messenger`. The client sends a `Message` with `what = 1`,
   one end of a socket pair in its data as `stream` (a `ParcelFileDescriptor`), and `replyTo`.
3. The server reads who is calling from `Message.sendingUid`, and answers:
   `what = 2`, connected; `what = 3`, not allowed, and it closes the stream.
4. On the stream they speak MCP as over stdio: JSON-RPC messages, one per line, in UTF-8.
5. Either one ends it by closing the stream. The client then unbinds.

## Who trusts whom

| | Checked by | How |
| --- | --- | --- |
| The client | The server | The user's yes, for the package and its certificate, read from the system |
| The server | The client | The certificate it had when the user chose it; if it changes, no connection |
| The commands | The client | Clak asks for each app and each command, as for any program |

Two apps that share a user id can't be told apart, and are refused.

## Why not a port

A server on `127.0.0.1` works too, and Clak can add one by its address. But any app can reach a
port, nobody can tell which app is behind it, and Android freezes an app in the background that
nobody is bound to.
