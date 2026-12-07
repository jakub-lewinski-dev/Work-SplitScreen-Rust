# Splitscreen Workspace (Rust)

Przepisanie aplikacji Electron „Work SplitScreen – LAN Notepad" od zera w Rust.
Jeden plik `.exe` (bez Node.js, bez Chromium), współpraca w sieci lokalnej.

## Budowanie i uruchomienie (Windows)

1. Zainstaluj Rust: <https://rustup.rs> (przy pytaniu o toolchain zostaw `x86_64-pc-windows-msvc`,
   instalator podpowie też wymagane „Build Tools for Visual Studio").
2. W katalogu projektu:

       cargo run --release

   Gotowy plik: `target\release\splitscreen-workspace.exe`.

## Zmienne środowiskowe (jak w wersji Electron)

| Zmienna | Znaczenie | Domyślnie |
|---|---|---|
| `PORT` | port serwera sesji | `3000` |
| `ACCESS_PIN` | PIN wymagany od dołączających | brak |
| `DATA_DIR` | gdzie leży `workspace.json` | `%APPDATA%\splitscreen-workspace\data` |

Domyślny katalog danych jest ten sam co w Electronie, więc istniejące pliki zostaną wczytane
(w tym stare tła rysunków zapisane jako `data:image/...`).

Sam serwer bez okna (odpowiednik `node server.js`): `splitscreen-workspace --server`.

## Układ kodu

    src/ot.rs        transformacja operacyjna tekstu (diff, apply, transform)
    src/protocol.rs  wiadomości JSON klient <-> serwer
    src/model.rs     typy plików, walidacja nazw i pociągnięć, limity
    src/server.rs    serwer axum + WebSocket, stan w pamięci, zapis do workspace.json
    src/net.rs       klient sieciowy (wątek, ponawianie połączenia, PIN)
    src/layout.rs    drzewo paneli, reguła maks. siatki 2x2
    src/paint.rs     raster 2000x1400 (tiny-skia), pociągnięcia, zoom/pan
    src/graph.rs     wykresy funkcji
    src/expr.rs      parser wyrażeń (bez eval, zwykły parser rekurencyjny)
    src/calc.rs      kalkulator
    src/app.rs       interfejs egui: panel boczny, panele, synchronizacja po stronie klienta
    tests/session.rs test integracyjny: prawdziwy serwer + 2 klienty

Testy: `cargo test` (19 jednostkowych + 2 integracyjne).
