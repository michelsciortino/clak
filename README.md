<p align="center">
  <img src="crates/clak-app/icons/icon.svg" width="112" height="112" alt="Clak">
</p>

<h1 align="center">Clak</h1>

<p align="center">
  <strong>Let the AI agents on your computer use your programs.</strong><br>
  Claude Code, Codex, Gemini CLI and OpenCode can use your desktop programs, MCP servers and REST APIs from one command line.
</p>

<p align="center">
  <a href="https://github.com/clakproject/clak/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/clakproject/clak?style=flat-square&label=release&color=2F5BEA"></a>
  <a href="https://github.com/clakproject/clak/actions/workflows/release.yml"><img alt="Release build" src="https://img.shields.io/github/actions/workflow/status/clakproject/clak/release.yml?branch=main&style=flat-square&label=build"></a>
  <a href="https://github.com/clakproject/clak/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/clakproject/clak/total?style=flat-square&color=2F5BEA"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-555?style=flat-square">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/github/license/clakproject/clak?style=flat-square&color=555"></a>
  <br>
  <a href="rust-toolchain.toml"><img alt="Rust version" src="https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fclakproject%2Fclak%2Fmain%2Frust-toolchain.toml&query=%24.toolchain.channel&label=Rust&color=000&logo=rust&logoColor=white&style=flat-square"></a>
  <img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white">
  <img alt="MCP 2025-11-25" src="https://img.shields.io/badge/MCP-2025--11--25-6E56CF?style=flat-square">
  <a href="https://github.com/clakproject/clak/commits/main"><img alt="Last commit" src="https://img.shields.io/github/last-commit/clakproject/clak/main?style=flat-square&color=555"></a>
</p>

<p align="center">
  <a href="#install"><strong>Install</strong></a> ·
  <a href="#how-it-works"><strong>How it works</strong></a> ·
  <a href="#extensions"><strong>Extensions</strong></a> ·
  <a href="docs/extensions.md"><strong>Write an extension</strong></a> ·
  <a href="docs/protocol.md"><strong>Protocol</strong></a> ·
  <a href="CHANGELOG.md"><strong>Changelog</strong></a>
</p>

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.png">
  <img alt="An agent in a terminal lists the programs it can use, reads Blender's commands and exports the open scene; beside it, the Clak panel shows the agents at work in Blender, Photoshop and GitHub" src="docs/images/hero-light.png" width="100%">
</picture>

<sub>The pictures show example data: the agents, programs and files are made up.</sub>

<p align="center">
  <strong>Extensions for your programs</strong><br>
  <a href="https://github.com/clakproject/clak-blender"><img alt="Clak for Blender" src="https://img.shields.io/badge/Blender-2F5BEA?style=for-the-badge"></a>
  <a href="https://github.com/clakproject/clak-cloudcompare"><img alt="Clak for CloudCompare" src="https://img.shields.io/badge/CloudCompare-2F5BEA?style=for-the-badge"></a>
  <a href="https://github.com/clakproject/clak-matlab"><img alt="Clak for MATLAB" src="https://img.shields.io/badge/MATLAB-2F5BEA?style=for-the-badge"></a>
  <a href="https://github.com/clakproject/clak-photoshop"><img alt="Clak for Photoshop" src="https://img.shields.io/badge/Photoshop-2F5BEA?style=for-the-badge"></a>
  <a href="https://github.com/clakproject/clak-qgis"><img alt="Clak for QGIS" src="https://img.shields.io/badge/QGIS-2F5BEA?style=for-the-badge"></a>
</p>

## What it does

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>🧩 Your programs, as they are right now</h3>
      An open program offers commands for the current document and selection.
      The agent works on your open file.
    </td>
    <td width="50%" valign="top">
      <h3>⌨️ One command line for everything</h3>
      Use <code>clak list</code> to see available programs.
      Run <code>clak &lt;program&gt; -h</code> for commands. Clak installs a skill that
      teaches agents to combine calls in scripts and pipes.
    </td>
  </tr>

  <tr>
    <td width="50%" valign="top">
      <h3>🔌 MCP servers and REST APIs too</h3>
      Find MCP servers on this computer, or add an HTTP address or a local stdio command.
      Add REST APIs from OpenAPI or by hand. Choose a name such as <code>clak github</code>
      or <code>clak weather</code>.
    </td>
    <td width="50%" valign="top">
      <h3>🛡️ You decide what runs</h3>
      By default, Clak asks before an agent uses a program. You can approve a command,
      require consent for each call or disable it. For unattended sessions, you can
      enable automatic approval.
    </td>
  </tr>

  <tr>
    <td width="50%" valign="top">
      <h3>👀 Everything in view</h3>
      The panel shows which agents use each program. Each call includes its result and duration.
    </td>
    <td width="50%" valign="top">
      <h3>🖥️ At home on each system</h3>
      Open Clak from the Windows tray or Mac menu bar. Clak uses system notifications,
      Mica on Windows 11 and glass on the Mac. On Linux, run
      <a href="docs/linux.md">the standalone hub</a>.
    </td>
  </tr>
</table>

## How it works

```mermaid
flowchart LR
  subgraph agents [Agents]
    cc(Claude Code)
    cx(Codex)
    more(Gemini CLI, OpenCode…)
  end
  hub{{"Clak hub<br/>on your computer"}}
  subgraph programs [Programs]
    desk("Desktop programs<br/>through an extension")
    mcp(MCP servers)
    api(REST APIs)
  end
  app["Clak app<br/>tray, panel"]
  you((You))

  cc & cx & more -- "clak" --> hub
  hub <--> desk & mcp & api
  hub <--> app
  app -- "what is connected, who uses it" --> you

  classDef brand fill:#2F5BEA,stroke:#2F5BEA,color:#fff
  class hub,app brand
```

1. **A program connects** to the Clak hub on your computer and offers its commands. MCP
   servers and REST APIs are connected from the panel.
2. **An agent finds them** with `clak list`, and reads a program's commands with
   `clak <program> -h`.
3. **The program runs the command** and sends the result back to the agent.
4. **The panel shows each call**, the agent, the program and the result.

Clak identifies the agent from the system process tree. Agents that use MCP can connect
through `clak-shim`. The hub listens on loopback and requires a token. Clak stores secrets
in the Mac keychain or protects them with DPAPI on Windows.

### MCP servers on this computer

Open **Programs**, select **Add**, then **Discover MCP servers…** to review the servers on
this computer. The automatic search reads local files. It does not start programs or contact servers.

- **Profile** shows a server from Claude Code, Claude Desktop, VS Code, Cursor, Windsurf,
  Gemini CLI, Codex or LM Studio.
- **Installed** means Clak found Xcode Tools, Figma or the JetBrains MCP plugin.
  You may need to open the app and enable its server.
- **Extension** shows a command from a Claude Desktop extension manifest.
- **Possible** means only the executable name on `PATH` suggests MCP.
  Select **Set up command** to review the path and arguments. Only test or save a command you trust.

Select **Check local HTTP** to try the default addresses for
[Figma](https://developers.figma.com/docs/figma-mcp-server/local-server-installation/) and
[JetBrains](https://support.jetbrains.com/hc/en-us/articles/40161045139346-How-to-enable-MCP-Server-on-the-IDE-backend-without-touching-UI).
Clak sends no credentials and calls no tools. **MCP replied** means a server answered at
that address. Check the reported name before you trust it. For other addresses
or ports, select **Add**, then **MCP server…**.

Select only servers you trust. **Import** starts the selected programs or connects to
their addresses. It can copy environment variables and bearer tokens. If two profiles
list the same server, select the profile with the credentials you want.

Some stdio servers need an open desktop app. Clak retries after 5 seconds and increases
the delay to at most 1 minute. Open the app and select **Retry now** to skip the delay.
If the server connects but has no commands, use **Refresh now** to check again.

Clak keeps the previous command list and permissions if the connection fails.
It never repeats a command after a lost connection. Check the result before you repeat
the command yourself.

### Permissions

By default, the first request for access opens a window at the center of the active screen.
Clak brings it to the front and shows one request at a time.

A program can declare that a command is read-only or destructive. For a REST API, the mark
comes from the HTTP method. Clak shows the mark and does not check it. The mark never
approves a command. In a program's approvals, **Approve all** and **Approve read-only** list
the commands before you confirm. They include the commands set to ask every time, but not
the disabled ones.

For unattended use, open **Settings → General** and turn on **Bypass permissions**. Choose
all agents or one connected agent, for one hour or until Clak quits. The bypass is off each
time Clak starts. Use it only if you trust the agents and local programs that it covers.
Clak then approves enabled commands, configuration changes and simple MCP confirmations
without a question. Agents can add and run local programs.

A bypass for all agents also approves new connections. A bypass for one agent ends when
that agent disconnects. Programs that connect still ask you, and so do Clak's settings: that
agent can't add servers or APIs without a question. The bypass covers only new
requests. Blocks and disabled commands still apply. Forms and browser sign-ins still need you.

**Status** and the tray show who the bypass covers and the time left. `clak status` tells an
agent whether the bypass covers it, and for how long.
When the bypass ends, the permissions that it gave also end.
Changes that agents already made stay in effect. For a single daemon session, use
`clak-daemon --bypass-permissions` as described in [Clak on Linux](docs/linux.md).

## Screenshots

<table>
  <tr>
    <td width="58%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/programs-dark.png">
        <img alt="The Programs page of the panel: Blender, Photoshop and QGIS on this computer, then two MCP servers, with the agents that use each one" src="docs/images/programs-light.png" width="100%">
      </picture>
    </td>
    <td width="42%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/consent-dark.png">
        <img alt="Clak's question: Claude Code wants to run a new command in Blender; allow this call only, this agent's session, or every agent until the command changes" src="docs/images/consent-light.png" width="100%">
      </picture>
    </td>
  </tr>
  <tr>
    <td align="center"><sub><b>Programs</b> shows what agents can use, and who uses it.</sub></td>
    <td align="center"><sub><b>A request</b> for the first call to a new command.</sub></td>
  </tr>
</table>

## Install

<table>
  <tr>
    <th>Windows</th>
    <th>macOS</th>
    <th>Linux</th>
  </tr>
  <tr>
    <td valign="top">Per-user x64 installer without administrator rights.<br><code>Clak_&lt;version&gt;_x64-setup.exe</code></td>
    <td valign="top">Apple silicon, signed with a Developer ID and notarized.<br><code>Clak_&lt;version&gt;_aarch64.dmg</code></td>
    <td valign="top">Static binaries for x64 and ARM include <code>clak</code>, <code>clak-shim</code> and <code>clak-daemon</code>.<br><code>clak_&lt;version&gt;_linux_x64.tar.gz</code></td>
  </tr>
</table>

<p align="center">
  <a href="https://github.com/clakproject/clak/releases/latest"><img alt="Download the latest release" src="https://img.shields.io/badge/Download-latest%20release-2F5BEA?style=for-the-badge"></a>
</p>

The app sets up the agent skill, `clak` in the PATH, MCP clients and automatic startup.
It keeps itself up to date. For terminal, web and unattended sessions, see
[Clak on Linux](docs/linux.md).

## Extensions

A desktop program joins Clak through an extension, which connects over a WebSocket on
loopback and offers its commands. These extensions are ready to install; each repository
explains how to build and install it.

<table>
  <tr>
    <td width="40%" valign="middle"><a href="https://github.com/clakproject/clak-blender"><img alt="Clak for Blender, Blender 5.1 or later" src="https://img.shields.io/badge/Blender-5.1%2B-2F5BEA?style=for-the-badge&labelColor=24292F"></a></td>
    <td valign="middle">Python in the open file, viewport images, the scene, API search and node trees.</td>
  </tr>
  <tr>
    <td valign="middle"><a href="https://github.com/clakproject/clak-cloudcompare"><img alt="Clak for CloudCompare, CloudCompare 2.14" src="https://img.shields.io/badge/CloudCompare-2.14-2F5BEA?style=for-the-badge&labelColor=24292F"></a></td>
    <td valign="middle">Python with <code>pycc</code>, 3D view images, the DB tree, API search, loading and saving files. Needs the PythonRuntime plug-in.</td>
  </tr>
  <tr>
    <td valign="middle"><a href="https://github.com/clakproject/clak-matlab"><img alt="Clak for MATLAB, R2025a or later" src="https://img.shields.io/badge/MATLAB-R2025a%2B-2F5BEA?style=for-the-badge&labelColor=24292F"></a></td>
    <td valign="middle">MATLAB code, figures and help; with Simulink, models to read, edit, simulate and capture. A preview: not yet run in MATLAB.</td>
  </tr>
  <tr>
    <td valign="middle"><a href="https://github.com/clakproject/clak-photoshop"><img alt="Clak for Photoshop, Photoshop 2024 or later" src="https://img.shields.io/badge/Photoshop-2024%2B-2F5BEA?style=for-the-badge&labelColor=24292F"></a></td>
    <td valign="middle">Open, save and export documents, UXP scripts as one History step, document and layer images, API search.</td>
  </tr>
  <tr>
    <td valign="middle"><a href="https://github.com/clakproject/clak-qgis"><img alt="Clak for QGIS, QGIS 4.0 or later" src="https://img.shields.io/badge/QGIS-4.0%2B-2F5BEA?style=for-the-badge&labelColor=24292F"></a></td>
    <td valign="middle">PyQGIS in the open project, map images, features by expression, API search and Processing algorithms.</td>
  </tr>
</table>

To connect another program, write your own extension:

- The [extension guide](docs/extensions.md) includes examples in
  [Python, JavaScript and C#](examples/) and in Rust with `clak-kit`.
- [Connecting an Android app](docs/android-apps.md) is the guide for apps on a phone.
- The [Clak extension protocol](docs/protocol.md) describes every message.

The protocol version is `clak_wire::PROTOCOL`. Clak updates the version and specification
for changes that break compatibility with older extensions.

## Documentation

| | |
| --- | --- |
| [Writing an extension](docs/extensions.md) | Connect a program to Clak, with examples in four languages |
| [Connecting an Android app](docs/android-apps.md) | Offer MCP from an app on a phone, or connect it to Clak |
| [The extension protocol](docs/protocol.md) | Every message between a program and the hub |
| [Clak on Linux](docs/linux.md) | The hub without an interface, for servers and containers |
| [Developing Clak](docs/development.md) | The crates, building, CI, packaging and releases |
| [Changelog](CHANGELOG.md) | What changes from one version to the next |

## Building

The Rust version is fixed in `rust-toolchain.toml`.

```bash
cargo build
cargo test
cargo build -p clak-app    # the app, with Tauri: not among the default members
```

The [development guide](docs/development.md) covers the crates, CI, tests with an
isolated configuration and the release process.

## License

Clak uses the [MIT license](LICENSE). The release script `scripts/notices.mjs` writes
the dependency notices to `THIRD-PARTY-NOTICES.txt`. Each release includes this file
and `LICENSE.txt` next to the app or the Linux binaries.

<br>

<p align="center">
  <img src="crates/clak-app/icons/icon.svg" width="28" height="28" alt=""><br>
  <sub>Made with Rust and Tauri, for Windows, macOS and Linux.</sub>
</p>
