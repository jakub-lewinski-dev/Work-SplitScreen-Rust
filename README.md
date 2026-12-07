# Splitscreen Workspace

> Polska wersja: [README.pl.md](README.pl.md)

A program for working together on a local network: notes, drawings, function graphs and a calculator
on one screen split into panels. Several people can edit the same files at the same time and see
each other's changes live.

This is a from-scratch rewrite of the Electron app "Work SplitScreen – LAN Notepad" in Rust:
a single `.exe`, no Node.js, no Chromium.

Original authors: Jakub Lewinski, Maciej Wiewióra.

**Note on the interface language:** the program's UI is in Polish. This README gives each label
as it appears on screen, followed by an English translation in parentheses, e.g.
**Hostuj sesję** (Host session).

---

## Table of contents

1. [Quick start](#quick-start)
2. [Building from source](#building-from-source)
3. [Networking: hosting and joining](#networking-hosting-and-joining)
4. [Sidebar and file list](#sidebar-and-file-list)
5. [Workspace: split screen](#workspace-split-screen)
6. [Text editor](#text-editor)
7. [Drawing (Paint)](#drawing-paint)
8. [Function graphs](#function-graphs)
9. [Calculator](#calculator)
10. [Where the data lives and how to get it out](#where-the-data-lives-and-how-to-get-it-out)
11. [Settings (environment variables)](#settings-environment-variables)
12. [Limits](#limits)
13. [Troubleshooting](#troubleshooting)
14. [Security](#security)
15. [Differences from the Electron version](#differences-from-the-electron-version)
16. [Internals (for developers)](#internals-for-developers)

---

## Quick start

1. Build the program (see below) or use a ready-made `splitscreen-workspace.exe`.
2. Run it. The program starts a session server itself and connects to it. The green status
   "Tryb: Host (Lokalny)" (Mode: Host (Local)) means everything works.
3. Click **+ Nowy element** (+ New item) and pick e.g. "Edytor tekstu" (Text editor). The file
   appears in the list on the left.
4. Drag the file from the list onto the dark area on the right. It opens in a panel.
5. For someone to join, they enter your IP with the port (e.g. `192.168.1.15:3000`) in the
   **Dołącz** (Join) field.

---

## Building from source

You need Rust (https://rustup.rs). On Windows the installer may ask for
"Build Tools for Visual Studio" with the "Desktop development with C++" workload.
After installing, open a **new** terminal.

```powershell
cd path\to\splitscreen-rs
cargo build --release
```

The result: `target\release\splitscreen-workspace.exe`. It is self-contained and can be copied
anywhere. The first build takes a few minutes.

Tests: `cargo test` (19 unit tests and 2 integration tests).

Alternative without Rust on your machine: push the project to GitHub; the workflow
`.github/workflows/windows.yml` builds the `.exe` (Actions tab, artifact `splitscreen-workspace-win`).

---

## Networking: hosting and joining

Every copy of the program contains a server. One person is the **host**, the others **join** them.
All files are stored and saved by the host's computer.

### The "Tryb połączenia LAN" (LAN connection mode) section in the sidebar

| Element | What it does |
|---|---|
| Status with a coloured dot | green: host mode; blue: connected to another host; orange: connecting or disconnected; red: error or PIN required |
| **Hostuj sesję** (Host session) | connects to the server on this computer and remembers that you are the host |
| IP field and **Dołącz** (Join) | connects to someone else's server. Enter e.g. `192.168.1.15` (port 3000 is added automatically) or `192.168.1.15:4000` |
| **PIN** field | the session PIN, if the host set one |

The program remembers the last address you joined and connects to it automatically on the next start.
Clicking **Hostuj sesję** switches back to host mode.

### How to join

1. The host finds their IP with `ipconfig` (the "IPv4 Address" line).
2. The host starts the program. On first run Windows asks about the firewall. Allow **private networks**.
3. Everyone else enters the host's IP and clicks **Dołącz**.
4. Everyone must be on the same local network (same Wi-Fi or LAN).

### Losing the connection

After a disconnect the program tries to reconnect up to 10 times, with a growing delay (1 to 5 s).
When the connection is back, the server sends the current state of all files, and any local changes
that could not be sent during the outage are replaced by the server's state.

### PIN

The host can require a PIN (the `ACCESS_PIN` variable, see below). With a wrong or missing PIN the
program shows a "Wymagany PIN" (PIN required) window.

---

## Sidebar and file list

The **◀** button in the header collapses the sidebar into a narrow strip, and **▶** restores it.

### The "+ Nowy element" (+ New item) menu

| Entry | What it does |
|---|---|
| Edytor tekstu (Text editor) | creates `Notatka_1.txt`, `Notatka_2.txt`… |
| Prosty Paint (Simple Paint) | creates `Rysunek_1.png`… |
| Kalkulator (Calculator) | opens a floating calculator window (local to you, not a file) |
| Wykres funkcji (graph) (Function graph) | creates `Wykres_1.graph`… |
| Otwórz plik z dysku… (Open file from disk…) | loads files from your computer (see below) |

A new file always appears for all participants. Creating files requires a connection to the server.

### Opening files from disk

You can select several at once. Supported extensions:

- **text:** `txt`, `md`, `js`, `json`, `html`, `css`, `csv`: open as notes (max. 5 MB);
- **graphs:** `graph`: the format is validated;
- **images:** `png`, `jpg`, `jpeg`, `gif`, `webp`, `bmp`: become a drawing with the image as its
  background. The image is centred on a white 2000×1400 canvas and scaled down if it does not fit
  (it is never scaled up).

If a file with that name already exists, the server adds a number, e.g. `notatka (2).txt`.

### File actions (icons next to the name)

| Icon | Action |
|---|---|
| ✏ (or double-click the name) | **rename**. Enter confirms, Esc cancels, clicking elsewhere also confirms |
| 💾 | **save to disk**: text and graphs as plain files, drawings as PNG with the background and all strokes |
| 🗑 | **delete** for all participants (asks for confirmation, cannot be undone) |

Renaming rules: the name must be unique, at most 100 characters, must not start or end with a space,
and must not contain `< > : " / \ | ? *`. You also cannot change the file type through the extension
(e.g. from `.txt` to `.png`). In these cases the server rejects the change and the program shows a message.

The file type comes from the extension: `.png` is a drawing, `.graph` is a graph, anything else is text.

A highlighted row background means the file is currently open in a panel.

---

## Workspace: split screen

You split the screen by dragging a file from the list onto the workspace.

- **Empty screen:** dropping a file opens it across the whole area.
- **Dropping on the middle of a panel:** the file replaces what was in that panel.
- **Dropping near an edge (25% of the width or height):** the panel splits in two.
  Left or top edge puts the new file on the left or on top; right or bottom edge puts it on the
  right or at the bottom.
- **Highlight while dragging:** blue means the drop will work, red means it is not allowed.
- **2×2 grid limit:** the screen can hold at most four panels. A disallowed drop changes nothing
  (the file does not disappear from the layout).
- **Dragging an already open file** moves it to the new place.

Each panel has two buttons in its top-right corner:

- square: **full screen** (the other panels are closed),
- cross: **close panel** (the file is not deleted, it just leaves the screen).

Between panels there is a divider: drag it to change proportions (range 15% to 85%).
The panel layout is **local**: each participant arranges their own screen.

---

## Text editor

A plain multi-line editor with syntax colouring and **concurrent editing**.

### Collaboration

Several people can type in the same file at once, even in the same paragraph.
Changes are transformed so that everyone ends up with identical text and nobody overwrites
anyone else's work. Your cursor stays in the right place when someone inserts text before it.

If the client detects a gap in the changes or the server rejects an operation, the program fetches
the full file state from the server and carries on from it.

### Syntax colouring

| Element | Colour |
|---|---|
| `function`, `let`, `const` | red |
| `true`, `false` | blue |
| `return` | purple |
| `for`, `if`, `while` | light purple |
| `( )` | yellow |
| `{ }` | purple |
| `< > =` | blue |
| text in `"quotes"` | blue |

Colouring works in every text file regardless of extension.

The size limit for a text file is 5 MB.

---

## Drawing (Paint)

The canvas is 2000×1400 pixels and shared by all participants. A drawing is **a background
(optional image) plus a list of strokes**, so several people drawing at once do not overwrite each
other's lines. Other people's strokes appear live while they draw (about every 50 ms).

### Toolbar

| Element | What it does |
|---|---|
| 12 coloured circles | quick colour choice (the selected one has a blue outline) |
| Colour field | any colour from the system picker |
| **Pędzel** (Brush) | draws in the chosen colour |
| **Gumka** (Eraser) | draws in white |
| **−**, slider, **+** | thickness from 1 to 50 px (current value shown next to it) |

Picking a colour from the palette automatically switches to the brush.

### Mouse controls

| Action | Effect |
|---|---|
| left button | draw (a single click makes a dot) |
| right or middle button and drag | pan the view |
| mouse wheel | zoom around the cursor (0.1× to 10×) |

Points outside the canvas are ignored. Very long lines (over 5000 points) are split into several strokes.

The eraser does not remove strokes from the list, it paints over them in white. That is why the
file grows with every stroke. The limit is 20,000 strokes per drawing.

### Saving

The 💾 icon in the file list saves the drawing as a **PNG** (background and all strokes merged into
one image). It works even if the drawing is not currently open in a panel.

---

## Function graphs

A graph panel has an expression field and a function list at the top, and a coordinate grid below.

### Adding a function

1. Type an expression in the field (e.g. `x^2` or `sin(x)`).
2. Press **Enter** or **+ Dodaj** (+ Add).
3. On an error you see a red message (e.g. "Nieznana funkcja: foo", Unknown function: foo).

Each function gets the next colour from a palette of six. The **×** button next to a function
removes it. **Wyśrodkuj** (Centre) restores the default view (centre of the plane, 50 px per unit).

### Supported expressions

| What | Syntax |
|---|---|
| variable | `x` |
| operators | `+` `-` `*` `/` `^` (power, right-associative: `2^3^2 = 512`) |
| parentheses | `( )` |
| functions | `sin`, `cos`, `tan`, `sqrt`, `abs`, `ln` (natural log), `log` (base 10), `exp` |
| constants | `pi`, `e` |
| implicit multiplication | `2x`, `2(x+1)`, `x(x+1)`, `3sin(x)` |
| numbers | `3`, `2.5`, `1e-3` |

Examples: `x^2 - 4`, `sin(x)/x`, `2^-x`, `sqrt(abs(x))`, `-x^2` (this is `-(x^2)`).

A function needs parentheses: `sin(x)`, not `sin x`. Expressions do not execute any code, they are
read by a plain parser.

### Controls

| Action | Effect |
|---|---|
| right or middle button and drag | pan the view |
| mouse wheel | zoom around the cursor (scale from 5 to 300 px per unit) |

The grid picks its spacing automatically (1, 2, 5, 10… × a power of ten), and curves are not joined
across asymptotes.

### Collaboration

The function list **and the view** (pan and zoom) are shared: one person's change is sent to the
others. With simultaneous changes, the last write wins.

A `.graph` file is plain JSON, so you can save it and open it elsewhere:

```json
{"version":1,"functions":[{"expression":"x^2","color":"#5865f2"}],"view":{"scale":50,"offsetX":0,"offsetY":0}}
```

---

## Calculator

A floating window that you can move, and you can open several at once
(**+ Nowy element → Kalkulator**). It is **local**: it is not a file and does not sync with others.

| Button | Action |
|---|---|
| `0`–`9`, `.` | enter a number (up to 15 characters, one decimal point) |
| `+` `−` `×` `÷` | operations |
| `=` | result |
| `C` | clear everything |
| `Del` | delete the last digit |
| `±` | change sign |

The calculator works **left to right with no operator precedence** (like a basic pocket calculator):
`2 + 3 × 4 =` gives `20`, not `14`. Results are rounded to 12 significant digits
(`0.1 + 0.2 = 0.3`). Division by zero gives "Błąd" (Error).

---

## Where the data lives and how to get it out

The server keeps everything in memory and saves it to **a single file**, `workspace.json`: 1 second
after the last change and when the window is closed. Files remain after you close the program and
come back on the next start.

| What | Where (Windows) |
|---|---|
| session files | `%APPDATA%\splitscreen-workspace\data\workspace.json` |
| settings (last host, PIN) | `%APPDATA%\splitscreen-workspace\settings.json` |

To open that folder: `Win + R`, paste `%APPDATA%\splitscreen-workspace\data`, Enter.

This directory is the same as in the Electron version, so old data is loaded (including drawing
backgrounds stored in the old format).

### Getting files out

- **One at a time:** the 💾 icon next to the file in the list.
- **In bulk (text and graphs)**, PowerShell:

```powershell
$d = Get-Content "$env:APPDATA\splitscreen-workspace\data\workspace.json" -Raw | ConvertFrom-Json
$out = Join-Path $HOME "Desktop\export"
New-Item -ItemType Directory -Force $out | Out-Null
foreach ($f in $d.files) {
  if ($null -ne $f.content) {
    [IO.File]::WriteAllText((Join-Path $out $f.fileName), $f.content)
  }
}
```

Drawings are a list of strokes, so the script does not export them. Save them with the 💾 icon.

### Cleaning up

- one file: the 🗑 icon,
- everything: close the program and delete `workspace.json` (with the program open, the server would
  write its in-memory state back),
- a throwaway session: start with a different data directory (the `DATA_DIR` variable).

---

## Settings (environment variables)

| Variable | Meaning | Default |
|---|---|---|
| `PORT` | session server port | `3000` |
| `ACCESS_PIN` | PIN required from people who join | none (no PIN) |
| `DATA_DIR` | directory with `workspace.json` | `%APPDATA%\splitscreen-workspace\data` |

PowerShell:

```powershell
$env:ACCESS_PIN = "1234"
$env:PORT = "4000"
.\target\release\splitscreen-workspace.exe
```

A non-default port must also be given when joining (`192.168.1.15:4000`).

**Server-only mode** (no window, the equivalent of `node server.js`):

```powershell
.\target\release\splitscreen-workspace.exe --server
```

Stop with `Ctrl + C` (the server saves its state before exiting).

---

## Limits

| Thing | Limit |
|---|---|
| number of files | 200 |
| name length | 100 characters |
| text file | 5 MB |
| graph file | 200 KB |
| background image | about 15 MB (after base64 encoding) |
| strokes per drawing | 20,000 |
| points in one stroke | 20,000 (lines longer than 5000 points are split) |
| network message | 20 MB |
| brush thickness | 1–50 px |

---

## Troubleshooting

| Problem | What to do |
|---|---|
| `cargo` is not recognized | Rust is not installed, or the terminal was opened before the installation. Install from rustup.rs and **open a new terminal** |
| Nobody can join | Allow the program on **private networks** in Windows Firewall, check the IP (`ipconfig`) and that everyone is on the same network |
| Port in use | Another copy already uses port 3000. The program then runs as a client of that server. Use `PORT` to start on a different one |
| "Wymagany PIN" (PIN required) | Enter the PIN in the PIN field and click **Dołącz**, or type it into the window |
| Red status "Błąd połączenia" (Connection error) | The host is off, the address is wrong, or the firewall blocks it. After fixing, click **Dołącz** |
| `.exe` icon does not show | Windows icon cache: copy the file elsewhere or run `ie4uinit.exe -show` |
| A file is not created | No connection to the server, the 200-file limit, or a bad name |
| Warnings during compilation | They do not affect how the program works. Include `error` messages in a bug report |

---

## Security

The program is meant for a **trusted local network**.

- The connection is not encrypted (plain WebSocket, `ws://`), so the PIN and file contents travel
  over the network in cleartext. The PIN protects against accidental joining, not against eavesdropping.
- The server listens on all interfaces (`0.0.0.0`). Do not expose port 3000 to the internet.
- Every participant can delete and rename all files.
- The server validates file names, colours, sizes and point counts, and ignores malformed messages.

---

## Differences from the Electron version

- A single `.exe` instead of an Electron app.
- The server no longer serves a web page, so every participant uses the program.
- The Paint toolbar is at the top of the panel, not floating over the canvas.
- Stylus eraser buttons are not recognised.
- Changed icons and look (e.g. no bold in syntax colouring).
- A failed drop of a file onto a panel does not remove anything from the layout.
- Electron's `workspace.json` loads unchanged.

---

## Internals (for developers)

The program consists of a server (axum, WebSocket), a network client and a UI (egui).
The server runs in the background of the same process, and the client connects to it over a plain WebSocket.

```
src/main.rs      startup: background server + window; the --server flag
src/app.rs       egui UI: sidebar, panels, client-side synchronisation
src/server.rs    axum + WebSocket server, in-memory state, saving to workspace.json
src/net.rs       network client (thread, reconnecting, PIN)
src/protocol.rs  JSON messages client <-> server
src/model.rs     file types, name and stroke validation, limits
src/ot.rs        operational transformation for text (diff, apply, transform)
src/layout.rs    panel tree, the 2×2 grid rule
src/paint.rs     2000×1400 raster (tiny-skia), strokes, zoom and pan
src/graph.rs     function graphs
src/expr.rs      expression parser (no eval)
src/calc.rs      calculator
src/jsnum.rs     JavaScript-compatible number formatting
src/theme.rs     colours and style
build.rs         embeds the icon in the .exe (Windows)
tests/session.rs integration test: a real server and two clients
```

### How text synchronisation works

1. Every change is an operation: "replace characters `[from, to)` with text".
2. The client sends one unconfirmed operation at a time, together with the version number it is based on.
3. The server transforms it against operations it stored in the meantime, applies it, and sends it
   to the others with a new version number. The sender gets an acknowledgement.
4. When a client receives someone else's operation, it transforms it against its own unconfirmed
   operation and any not-yet-sent local edits, and only then applies it, moving the cursor.
5. All server messages go through a single ordered channel, so a client always sees someone else's
   version N before its own acknowledgement of version N+1. This keeps documents from diverging.

### Protocol

Messages are JSON with a `type` field (kebab-case), e.g. `text-op`, `paint-part`, `paint-stroke`,
`graph-content-change`, `open-file`, `rename-file`, `delete-file`. After connecting, the server sends
`files-state` with the full state. The PIN is passed in the connection URL: `ws://host:3000/ws?pin=…`.
