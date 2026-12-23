# Clak on Android (proposal)

**Status: draft for discussion.** Written against `main` at `e80d47a` (0.4). Of what follows,
a prototype has the parts that stay on the phone: the hub in a foreground service, the bound
service for the apps, the questions, and a test app. Nothing is reachable from outside the
phone: remote access, and so Claude, isn't there.

## Goal

Run the hub on an Android phone, so that:

1. apps on the phone offer their commands to Clak, as desktop programs do;
2. Claude reaches all of them through **one custom connector**;
3. the user decides on the phone which app Claude may use, and which commands.

The first real program is a RAW photo editor: Claude reads a small preview, sets the
controls and exports, while the RAW files stay on the phone.

```text
Claude ──HTTPS──▶ tunnel ──▶ Clak for Android ──Binder──▶ app A (photo editor)
                              hub + MCP server └─Binder──▶ app B
                                    │
                                    └─▶ notification: the user allows or denies
```

Out of scope for the first version: agents that run on the phone, `clak` on Android's
command line, MCP servers over stdio, controlling apps that have no Clak extension.

## What we can keep

- **The hub.** It builds for Android and runs on a phone (`crates/clak-android`). Its one
  change is `Hub::connect`, for a connection that doesn't come through the port.
- **The three tools.** `clak-shim` offers `programs`, `commands` and `run`, and they never
  change. A connector needs exactly this: a new app doesn't change Claude's tool list.
- **Images in results.** The shim already passes them through.
- **The question's link.** `HubOptions::question_link` answers an agent at once while the
  question stays open. A notification can work the same way.
- **The traits.** `Platform`, `ConsentPrompt` and `SecretBox` are where Android plugs in.

## What has to change

### 1. A remote MCP server

`clak-shim` speaks MCP over stdio only. Claude's custom connectors connect from Anthropic's
servers, never from the phone itself, so Clak needs:

- **Streamable HTTP**, on loopback, with a tunnel in front;
- **OAuth**: protected resource metadata, authorization server metadata, PKCE with S256,
  Dynamic Client Registration, short access tokens and rotating refresh tokens. Hosted
  Claude apps return to `https://claude.ai/api/mcp/auth_callback`
  ([requirements](https://claude.com/docs/connectors/building/authentication)).

The message handling in `shim.rs` (`dispatch`, `tools`, `call`) should move to a module
used by both transports, rather than be written twice.

A hosted tool call ends after 240 seconds
([limits](https://claude.com/docs/connectors/building)). A question may stay unanswered for
longer, so `run` returns "waiting for the user" and Claude tries again after the answer.

**Signing in.** The authorization page is public, so opening it must not be enough. It
shows a short code, and the user approves the same code in Clak on the phone. No password.

### 2. Who is asking: agents

`Platform::agent_of` starts from a process id, and `AgentIdentity` is keyed by
`pid:started`. A remote client has no process here. Proposal:

```rust
enum AgentOrigin {
    Process { pid: u32, started: i64 /* … as today */ },
    Remote { client: ClientId, grant: GrantId },
}
```

- The HTTP server makes the `Remote` identity from the verified token. Nothing in the
  request's body can choose it.
- `is_alive` becomes "the grant is not revoked or expired".
- **A limit to accept:** Claude's conversations share one grant, so "for this session" can't
  mean one conversation. For a remote agent it should mean a time, such as one hour.

### 3. Who is answering: apps

On Linux, `attest_loopback` finds a program through `/proc/net/tcp`. Since Android 10 apps
can't read `/proc/net`
([privacy changes](https://developer.android.com/about/versions/10/privacy/changes)), and
an app can't read another app's files, so it can't read `daemon.json` either.

So there is a **bound service** instead of the port and the token (`ConnectService`).

1. The app binds to Clak's service.
2. Clak reads the caller with `Binder.getCallingUid()`, then its package and the SHA-256 of
   its signing certificate from `PackageManager`.
3. Clak returns one end of a socket pair. The current protocol runs on it, unchanged.

An app is remembered by package **and** certificate: an update keeps its permission, a
different app with the same name doesn't get it. UIDs shared by several packages are refused.

In `clak-hub`, `app_channel::serve` takes any stream and says where the origin comes from:
from the two ports, as before, or already attested. The desktop behaves as it did.

The app side is a small Kotlin library, `android/kit`: bind, register, offer commands, answer
calls. `android/sample` is the smallest app that uses it.

**Awake.** Android freezes the apps that aren't in front, and a frozen app doesn't answer a
command. While an app is connected, Clak binds to a service of the library in that app, and
so lends it the priority of its own foreground service. An app can hold this only as long as it
keeps the connection's binder; one the user denied should lose it at once, and today it
is the library, not Clak, that lets go.

### 4. Questions

What the hub has to show waits in a queue (`clak-android`'s `Screen`) until Kotlin takes it: its
questions, and what the desktop's panel gets, the state and the log. So the app has the
desktop's tabs, Status, Programs, Log and Settings, in one window (`MainActivity`, `Pages`).

A question opens as a page of that window when Clak is on screen; otherwise there is a
notification, which opens it. **Allow** exists only on the page, after unlocking the phone;
**Deny** is also on the notification. Leaving the page isn't an answer: the question waits in
Status, and in its notification once the user leaves Clak, until the hub withdraws it after
120 seconds. Without permission to post notifications, the hub can ask only while Clak is
open, and says so.

The question has the same parts, order and words as on the desktop:
see [the design system](design-system.md).

### 5. Living in the background

The hub runs in a foreground service with a visible notification and a Stop button, until the
user stops it. If Android ends the process to make room, it starts the service again; if it
doesn't allow that, a notification says that the hub has stopped. Some makers' battery savers
end apps anyway: Clak can't prevent it, only be excluded from them in the phone's settings.
Since Android 14 the notification can be swiped away, and the hub keeps running.

Its type is `specialUse`, to be confirmed: `dataSync` is limited to
[6 hours in 24](https://developer.android.com/develop/background-work/services/fgs/timeout)
for apps that target Android 15; `specialUse` needs a justification on Google Play.

Remote access is **off by default**, turned on by the user, and turns itself off after a
chosen time.

### 6. Secrets

Tokens and keys go in a `FileBox` with a `BlobCipher` whose key is in the Android Keystore.
Clak's data is excluded from Android's cloud backup.

## Security

Today the hub listens on loopback only, and that is a promise of the README. This proposal
adds a way in from the internet, so it should be a separate, optional crate
(`clak-remote`) that the desktop builds don't include unless we decide so.

| Risk | Answer |
| --- | --- |
| Someone finds the tunnel's address | No tool without a token; the sign-in needs approval on the phone |
| A token is stolen | Short life, rotation, one tap to revoke; new apps and commands still ask |
| Text in a photo or a file misleads Claude | Permissions per app and per command; writes ask by default |
| An app pretends to be another | UID and signing certificate, read from the system |
| The tunnel's provider reads the traffic | Stated clearly in the app; see the open questions |
| A bypass is left on | No bypass for remote agents |
| A remote agent widens its own access | `settings` isn't offered to remote agents |

## Where we are

On a phone, with the first prototype: the hub starts, the test app connects after the user's
yes, and its three commands run, the one that returns a picture included.

To be tried: the hub and a connected app after some time with the screen off; what the
makers' battery savers do; Android stopping the process and starting it again.

Next: the agreement on the security section, then step 4.

## Building the prototype

It needs JDK 21, the Android SDK with the NDK named in `android/app/build.gradle.kts`, and Rust's
two targets:

```bash
rustup target add aarch64-linux-android x86_64-linux-android
cd android && ./gradlew assembleDebug
```

`.github/workflows/android.yml` does the same and keeps the APK as an artifact of the run.
It is signed with that run's own debug key: before installing a newer one, uninstall the
one on the phone. A release needs a key of ours, and is not set up.

## Steps

Each one is a pull request of its own.

1. **Hub** (done): `app_channel::serve` on any attested stream. No change in behaviour.
2. **Agent:** the shim's messages in a module shared by the transports. No change in behaviour.
3. **Android prototype** (done, to be tried on a phone): the hub in an app, the bound service,
   the questions, the panel, and a test app. Its commands are called from Clak's own screen,
   directly or as an agent would, with its questions, without internet.
4. **Remote access:** `AgentOrigin`, Streamable HTTP, OAuth, notifications.
5. **End to end:** Claude runs the test app's command through a tunnel.
6. **The photo editor**, as a separate project.

Steps 1 to 3 don't expose anything to the network. Step 4 should start only once we agree on
the security section.

## Open questions

1. Does remote access belong in Clak, or in a separate project that uses its crates?
2. If it does, should the desktop have it too?
3. Which tunnel first: one the user sets up (Cloudflare, ngrok, Tailscale Funnel), or one
   built in? With a built-in one, who runs it and pays for it?
4. Tauri for the Android app, to share `ui/`, or Kotlin with the hub as a library? The bound
   service and the notifications need Kotlin either way.
5. Google Play, or APK and F-Droid only? It decides the foreground service's type.
6. The oldest Android version to support. Android 10 is a natural minimum.
