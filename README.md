# Splitscreen Workspace

Program do wspólnej pracy w sieci lokalnej: notatki, rysunki, wykresy funkcji i kalkulator
na jednym ekranie podzielonym na panele. Kilka osób może edytować te same pliki w tym samym czasie
i widzi zmiany innych na żywo.

To przepisanie aplikacji Electron „Work SplitScreen – LAN Notepad" od zera w Rust:
jeden plik `.exe`, bez Node.js i bez Chromium.

Autorzy oryginału: Jakub Lewinski, Maciej Wiewióra.

---

## Spis treści

1. [Szybki start](#szybki-start)
2. [Budowanie ze źródeł](#budowanie-ze-źródeł)
3. [Praca w sieci: host i dołączanie](#praca-w-sieci-host-i-dołączanie)
4. [Panel boczny i lista plików](#panel-boczny-i-lista-plików)
5. [Obszar roboczy: podział ekranu](#obszar-roboczy-podział-ekranu)
6. [Edytor tekstu](#edytor-tekstu)
7. [Rysowanie (Paint)](#rysowanie-paint)
8. [Wykresy funkcji](#wykresy-funkcji)
9. [Kalkulator](#kalkulator)
10. [Gdzie leżą dane i jak je wyciągnąć](#gdzie-leżą-dane-i-jak-je-wyciągnąć)
11. [Ustawienia (zmienne środowiskowe)](#ustawienia-zmienne-środowiskowe)
12. [Limity](#limity)
13. [Rozwiązywanie problemów](#rozwiązywanie-problemów)
14. [Bezpieczeństwo](#bezpieczeństwo)
15. [Różnice względem wersji Electron](#różnice-względem-wersji-electron)
16. [Budowa programu (dla programistów)](#budowa-programu-dla-programistów)

---

## Szybki start

1. Zbuduj program (patrz niżej) albo użyj gotowego `splitscreen-workspace.exe`.
2. Uruchom go. Program sam startuje serwer sesji i łączy się z nim. Status
   „Tryb: Host (Lokalny)" na zielono oznacza, że wszystko działa.
3. Kliknij **+ Nowy element** i wybierz np. „Edytor tekstu". Plik pojawi się na liście po lewej.
4. Przeciągnij plik z listy na ciemny obszar po prawej. Otworzy się w panelu.
5. Żeby ktoś dołączył, poda Twoje IP z portem (np. `192.168.1.15:3000`) w polu **Dołącz**.

---

## Budowanie ze źródeł

Wymagany jest Rust (https://rustup.rs). Na Windowsie instalator może poprosić o
„Build Tools for Visual Studio" z pakietem „Programowanie aplikacji klasycznych w C++".
Po instalacji otwórz nowy terminal.

```powershell
cd ścieżka\do\splitscreen-rs
cargo build --release
```

Gotowy plik: `target\release\splitscreen-workspace.exe`. Jest samodzielny, można go skopiować
w dowolne miejsce. Pierwsza kompilacja trwa kilka minut.

Testy: `cargo test` (19 jednostkowych i 2 integracyjne).

Alternatywa bez Rusta u siebie: wrzuć projekt na GitHuba, a workflow
`.github/workflows/windows.yml` zbuduje `.exe` (zakładka Actions, artefakt `splitscreen-workspace-win`).

---

## Praca w sieci: host i dołączanie

Każda kopia programu zawiera serwer. Jedna osoba jest **hostem**, pozostałe do niej **dołączają**.
Wszystkie pliki trzyma i zapisuje komputer hosta.

### Sekcja „Tryb połączenia LAN" w panelu bocznym

| Element | Działanie |
|---|---|
| Status z kolorową kropką | zielony: tryb hosta, niebieski: połączono z innym hostem, pomarańczowy: łączenie lub rozłączono, czerwony: błąd lub wymagany PIN |
| **Hostuj sesję** | łączy z własnym serwerem na tym komputerze i zapamiętuje, że to Ty jesteś hostem |
| Pole IP i **Dołącz** | łączy z cudzym serwerem. Wpisz np. `192.168.1.15` (port 3000 zostanie dodany sam) albo `192.168.1.15:4000` |
| Pole **PIN** | PIN sesji, jeśli host go ustawił |

Program pamięta ostatni adres, do którego dołączyłeś, i przy następnym uruchomieniu łączy się
z nim automatycznie. Kliknięcie **Hostuj sesję** wraca do trybu hosta.

### Jak dołączyć

1. Host sprawdza swoje IP komendą `ipconfig` (linia „Adres IPv4").
2. Host uruchamia program. Przy pierwszym starcie Windows zapyta o Zaporę. Trzeba zezwolić na **sieci prywatne**.
3. Pozostali wpisują IP hosta i klikają **Dołącz**.
4. Wszyscy muszą być w tej samej sieci lokalnej (to samo Wi-Fi lub LAN).

### Utrata połączenia

Po rozłączeniu program próbuje połączyć się ponownie do 10 razy, z rosnącą przerwą (od 1 do 5 s).
Po powrocie serwer wysyła aktualny stan wszystkich plików, a Twoje lokalne zmiany niewysłane w trakcie
awarii są nadpisywane stanem z serwera.

### PIN

Host może wymagać PIN-u (zmienna `ACCESS_PIN`, patrz niżej). Przy złym lub brakującym PIN-ie
program wyświetli okno „Wymagany PIN".

---

## Panel boczny i lista plików

Przycisk **◀** w nagłówku chowa panel do wąskiego paska, a **▶** przywraca go.

### Menu „+ Nowy element"

| Pozycja | Co robi |
|---|---|
| Edytor tekstu | tworzy `Notatka_1.txt`, `Notatka_2.txt`… |
| Prosty Paint | tworzy `Rysunek_1.png`… |
| Kalkulator | otwiera pływające okno kalkulatora (tylko u Ciebie, nie jest plikiem) |
| Wykres funkcji (graph) | tworzy `Wykres_1.graph`… |
| Otwórz plik z dysku… | wczytuje pliki z komputera (patrz niżej) |

Nowy plik zawsze pojawia się u wszystkich uczestników. Wymaga to połączenia z serwerem.

### Otwieranie plików z dysku

Można zaznaczyć kilka naraz. Obsługiwane rozszerzenia:

- **tekstowe:** `txt`, `md`, `js`, `json`, `html`, `css`, `csv`: otwierają się jako notatki (maks. 5 MB);
- **wykresy:** `graph`: sprawdzana jest poprawność formatu;
- **obrazy:** `png`, `jpg`, `jpeg`, `gif`, `webp`, `bmp`: stają się rysunkiem z obrazem jako tłem.
  Obraz jest wycentrowany na białej kanwie 2000×1400 i zmniejszany, jeśli się nie mieści (nigdy nie jest powiększany).

Jeśli plik o takiej nazwie już istnieje, serwer doda numer, np. `notatka (2).txt`.

### Akcje na pliku (ikony przy nazwie)

| Ikona | Akcja |
|---|---|
| ✏ (albo dwuklik na nazwie) | **zmiana nazwy**. Enter zatwierdza, Esc anuluje, kliknięcie obok też zatwierdza |
| 💾 | **zapis na dysku**: tekst i wykres jako zwykły plik, rysunek jako PNG z tłem i wszystkimi liniami |
| 🗑 | **usunięcie** dla wszystkich uczestników (z potwierdzeniem, bez cofania) |

Zasady zmiany nazwy: nazwa nie może się powtarzać, mieć więcej niż 100 znaków, zaczynać się ani kończyć
spacją ani zawierać znaków `< > : " / \ | ? *`. Nie można też zmienić typu pliku przez rozszerzenie
(np. z `.txt` na `.png`). W takich przypadkach serwer odrzuci zmianę i program pokaże komunikat.

Typ pliku wynika z rozszerzenia: `.png` to rysunek, `.graph` to wykres, wszystko inne to tekst.

Podświetlone tło wiersza oznacza, że plik jest teraz otwarty w którymś panelu.

---

## Obszar roboczy: podział ekranu

Ekran dzielisz przeciągając plik z listy na obszar roboczy.

- **Pusty ekran:** upuszczenie pliku otwiera go na całym obszarze.
- **Upuszczenie na środek panelu:** plik zastępuje to, co było w tym panelu.
- **Upuszczenie przy krawędzi (25% szerokości lub wysokości):** panel dzieli się na dwa.
  Lewa lub górna krawędź daje nowy plik po lewej lub u góry, prawa lub dolna po prawej lub u dołu.
- **Podświetlenie podczas przeciągania:** niebieskie oznacza, że upuszczenie zadziała,
  czerwone, że jest niedozwolone.
- **Limit siatki 2×2:** na ekranie mogą być co najwyżej cztery panele. Niedozwolone upuszczenie
  niczego nie zmienia (plik nie znika z układu).
- **Przeciągnięcie pliku już otwartego** przenosi go w nowe miejsce.

Każdy panel ma w prawym górnym rogu dwa przyciski:

- kwadrat: **na pełny ekran** (pozostałe panele są zamykane),
- krzyżyk: **zamknij panel** (plik nie jest usuwany, tylko znika z ekranu).

Między panelami jest suwak: przeciągnij go, żeby zmienić proporcje (zakres od 15% do 85%).
Układ paneli jest **lokalny**: każdy uczestnik układa sobie ekran po swojemu.

---

## Edytor tekstu

Zwykły edytor wieloliniowy z kolorowaniem składni i **współbieżną edycją**.

### Współpraca

Kilka osób może pisać w tym samym pliku jednocześnie, także w tym samym akapicie.
Zmiany są przekształcane tak, żeby każdy skończył z identycznym tekstem i żeby nikt nie nadpisał
cudzej pracy. Twój kursor zostaje na właściwym miejscu, kiedy ktoś wstawi tekst wcześniej.

Jeśli klient wykryje lukę w zmianach albo serwer odrzuci operację, program pobiera pełny stan pliku
z serwera i kontynuuje od niego.

### Kolorowanie składni

| Element | Kolor |
|---|---|
| `function`, `let`, `const` | czerwony |
| `true`, `false` | niebieski |
| `return` | fioletowy |
| `for`, `if`, `while` | jasnofioletowy |
| `( )` | żółty |
| `{ }` | fioletowy |
| `< > =` | niebieski |
| tekst w `"cudzysłowach"` | niebieski |

Kolorowanie działa w każdym pliku tekstowym, niezależnie od rozszerzenia.

Limit rozmiaru pliku tekstowego to 5 MB.

---

## Rysowanie (Paint)

Kanwa ma 2000×1400 pikseli i jest wspólna dla wszystkich uczestników. Rysunek to **tło (opcjonalny
obraz) plus lista pociągnięć**, więc kilka osób rysujących naraz nie nadpisuje swoich linii.
Cudze pociągnięcia widać na żywo, w trakcie rysowania (co ok. 50 ms).

### Pasek narzędzi

| Element | Działanie |
|---|---|
| 12 kolorowych kółek | szybki wybór koloru (zaznaczony ma niebieski obrys) |
| Pole koloru | dowolny kolor z palety systemowej |
| **Pędzel** | rysowanie wybranym kolorem |
| **Gumka** | rysuje na biało |
| **−**, suwak, **+** | grubość od 1 do 50 px (aktualna wartość obok) |

Wybranie koloru z palety automatycznie przełącza na pędzel.

### Sterowanie myszą

| Akcja | Efekt |
|---|---|
| lewy przycisk | rysowanie (samo kliknięcie stawia kropkę) |
| prawy lub środkowy przycisk i przeciąganie | przesuwanie widoku |
| kółko myszy | powiększanie i pomniejszanie wokół kursora (od 0,1× do 10×) |

Rysunek nie jest przycinany do widoku. Punkty poza kanwą są ignorowane. Bardzo długie linie
(ponad 5000 punktów) są dzielone na kilka pociągnięć.

Gumka nie usuwa pociągnięć z listy, tylko zamalowuje je na biało. Dlatego rozmiar pliku rośnie
z każdą kreską. Limit to 20 000 pociągnięć na rysunek.

### Zapis

Ikona 💾 na liście plików zapisuje rysunek jako **PNG** (tło i wszystkie linie złożone w jeden obraz).
Działa także wtedy, gdy rysunek nie jest akurat otwarty w panelu.

---

## Wykresy funkcji

Panel wykresu ma u góry pole wyrażenia i listę funkcji, a pod spodem siatkę ze współrzędnymi.

### Dodawanie funkcji

1. Wpisz wyrażenie w polu (np. `x^2` albo `sin(x)`).
2. Wciśnij **Enter** albo **+ Dodaj**.
3. Przy błędzie zobaczysz czerwony komunikat (np. „Nieznana funkcja: foo").

Każda funkcja dostaje kolejny kolor z palety sześciu. Przycisk **×** przy funkcji ją usuwa.
**Wyśrodkuj** przywraca widok domyślny (środek układu, skala 50 px na jednostkę).

### Obsługiwane wyrażenia

| Co | Zapis |
|---|---|
| zmienna | `x` |
| operatory | `+` `-` `*` `/` `^` (potęga, prawostronna: `2^3^2 = 512`) |
| nawiasy | `( )` |
| funkcje | `sin`, `cos`, `tan`, `sqrt`, `abs`, `ln` (logarytm naturalny), `log` (dziesiętny), `exp` |
| stałe | `pi`, `e` |
| mnożenie domyślne | `2x`, `2(x+1)`, `x(x+1)`, `3sin(x)` |
| liczby | `3`, `2.5`, `1e-3` |

Przykłady: `x^2 - 4`, `sin(x)/x`, `2^-x`, `sqrt(abs(x))`, `-x^2` (to jest `-(x^2)`).

Funkcja musi mieć nawias: `sin(x)`, nie `sin x`. Wyrażenia nie wykonują żadnego kodu, są czytane
zwykłym parserem.

### Sterowanie

| Akcja | Efekt |
|---|---|
| prawy lub środkowy przycisk i przeciąganie | przesuwanie widoku |
| kółko myszy | powiększanie wokół kursora (skala od 5 do 300 px na jednostkę) |

Siatka dobiera odstępy automatycznie (1, 2, 5, 10… × potęga dziesięciu), a krzywe nie są łączone
przez asymptoty.

### Współpraca

Lista funkcji **i widok** (przesunięcie i powiększenie) są wspólne: zmiana jednej osoby jest wysyłana
innym. Przy jednoczesnych zmianach wygrywa ostatni zapis.

Plik `.graph` to zwykły JSON, więc można go zapisać i otworzyć gdzie indziej:

```json
{"version":1,"functions":[{"expression":"x^2","color":"#5865f2"}],"view":{"scale":50,"offsetX":0,"offsetY":0}}
```

---

## Kalkulator

Pływające okienko, które można przesuwać i otworzyć kilka naraz (**+ Nowy element → Kalkulator**).
Jest **lokalny**: nie jest plikiem i nie synchronizuje się z innymi.

| Przycisk | Działanie |
|---|---|
| `0`–`9`, `.` | wpisywanie liczby (do 15 znaków, jedna kropka) |
| `+` `−` `×` `÷` | działania |
| `=` | wynik |
| `C` | czyści wszystko |
| `Del` | kasuje ostatnią cyfrę |
| `±` | zmienia znak |

Kalkulator liczy **od lewej do prawej, bez priorytetu działań** (jak zwykły kalkulator kieszonkowy):
`2 + 3 × 4 =` daje `20`, nie `14`. Wyniki są zaokrąglane do 12 cyfr znaczących
(`0,1 + 0,2 = 0,3`). Dzielenie przez zero daje „Błąd".

---

## Gdzie leżą dane i jak je wyciągnąć

Serwer trzyma wszystko w pamięci i zapisuje do **jednego pliku** `workspace.json`: 1 sekundę po
ostatniej zmianie oraz przy zamknięciu okna. Pliki zostają po zamknięciu programu i wracają
przy następnym uruchomieniu.

| Co | Gdzie (Windows) |
|---|---|
| pliki sesji | `%APPDATA%\splitscreen-workspace\data\workspace.json` |
| ustawienia (ostatni host, PIN) | `%APPDATA%\splitscreen-workspace\settings.json` |

Otworzysz ten folder: `Win + R`, wklej `%APPDATA%\splitscreen-workspace\data`, Enter.

Ten katalog jest taki sam jak w wersji Electron, więc stare dane zostaną wczytane (w tym tła
rysunków zapisane w starym formacie).

### Wyciąganie plików

- **Pojedynczo:** ikona 💾 przy pliku na liście.
- **Hurtowo (tekst i wykresy)**, PowerShell:

```powershell
$d = Get-Content "$env:APPDATA\splitscreen-workspace\data\workspace.json" -Raw | ConvertFrom-Json
$out = Join-Path $HOME "Desktop\eksport"
New-Item -ItemType Directory -Force $out | Out-Null
foreach ($f in $d.files) {
  if ($null -ne $f.content) {
    [IO.File]::WriteAllText((Join-Path $out $f.fileName), $f.content)
  }
}
```

Rysunki to lista pociągnięć, więc skrypt ich nie wyeksportuje. Zapisz je ikoną 💾.

### Czyszczenie

- jeden plik: ikona 🗑,
- wszystko: zamknij program i usuń `workspace.json` (przy otwartym programie serwer zapisze stan
  z pamięci z powrotem),
- osobna sesja próbna: uruchom z innym katalogiem danych (zmienna `DATA_DIR`).

---

## Ustawienia (zmienne środowiskowe)

| Zmienna | Znaczenie | Domyślnie |
|---|---|---|
| `PORT` | port serwera sesji | `3000` |
| `ACCESS_PIN` | PIN wymagany od dołączających | brak (bez PIN-u) |
| `DATA_DIR` | katalog z `workspace.json` | `%APPDATA%\splitscreen-workspace\data` |

PowerShell:

```powershell
$env:ACCESS_PIN = "1234"
$env:PORT = "4000"
.\target\release\splitscreen-workspace.exe
```

Inny port musi być podany także przy dołączaniu (`192.168.1.15:4000`).

**Tryb samego serwera** (bez okna, odpowiednik `node server.js`):

```powershell
.\target\release\splitscreen-workspace.exe --server
```

Zatrzymanie: `Ctrl + C` (serwer zapisuje stan przed wyjściem).

---

## Limity

| Rzecz | Limit |
|---|---|
| liczba plików | 200 |
| długość nazwy | 100 znaków |
| plik tekstowy | 5 MB |
| plik wykresu | 200 KB |
| obraz tła | ok. 15 MB (po kodowaniu base64) |
| pociągnięcia na rysunek | 20 000 |
| punkty w jednym pociągnięciu | 20 000 (linie dłuższe niż 5000 punktów są dzielone) |
| wiadomość sieciowa | 20 MB |
| grubość pędzla | 1–50 px |

---

## Rozwiązywanie problemów

| Problem | Co zrobić |
|---|---|
| `cargo` is not recognized | Rust nie jest zainstalowany albo terminal został otwarty przed instalacją. Zainstaluj z rustup.rs i **otwórz nowy terminal** |
| Nikt nie może dołączyć | Zezwól programowi na **sieci prywatne** w Zaporze Windows, sprawdź IP (`ipconfig`) i czy wszyscy są w tej samej sieci |
| Port zajęty | Inna kopia już używa portu 3000. Program działa wtedy jako klient tamtego serwera. Użyj `PORT`, żeby wystartować na innym |
| „Wymagany PIN" | Wpisz PIN w polu PIN i kliknij **Dołącz** albo podaj go w oknie |
| Czerwony status „Błąd połączenia" | Host jest wyłączony, adres jest zły albo zapora blokuje. Po poprawieniu kliknij **Dołącz** |
| Ikona `.exe` się nie pokazuje | Cache ikon Windowsa: skopiuj plik w inne miejsce lub uruchom `ie4uinit.exe -show` |
| Plik nie tworzy się | Brak połączenia z serwerem, limit 200 plików albo zła nazwa |
| Ostrzeżenia przy kompilacji | Nie wpływają na działanie programu. Błędy (`error`) wklej do zgłoszenia |

---

## Bezpieczeństwo

Program jest przeznaczony do **zaufanej sieci lokalnej**.

- Połączenie nie jest szyfrowane (zwykły WebSocket, `ws://`), więc PIN i treść plików przechodzą
  przez sieć jawnym tekstem. PIN chroni przed przypadkowym dołączeniem, nie przed podsłuchem.
- Serwer nasłuchuje na wszystkich interfejsach (`0.0.0.0`). Nie wystawiaj portu 3000 do internetu.
- Każdy uczestnik może usuwać i zmieniać nazwy wszystkich plików.
- Serwer waliduje nazwy plików, kolory, rozmiary i liczbę punktów, a błędne wiadomości ignoruje.

---

## Różnice względem wersji Electron

- Jeden plik `.exe` zamiast aplikacji Electron.
- Serwer nie udostępnia już strony w przeglądarce, więc każdy uczestnik używa programu.
- Pasek narzędzi Painta jest na górze panelu, a nie nad kanwą.
- Pióro z gumką (rysik) nie jest rozpoznawane.
- Zmienione ikony i wygląd (m.in. bez pogrubień w kolorowaniu składni).
- Nieudane upuszczenie pliku na panel niczego nie usuwa z układu.
- Dane z Electrona (`workspace.json`) wczytują się bez zmian.

---

## Budowa programu (dla programistów)

Program składa się z serwera (axum, WebSocket), klienta sieciowego i interfejsu (egui).
Serwer działa w tle tego samego procesu, a klient łączy się z nim zwykłym WebSocketem.

```
src/main.rs      start: serwer w tle + okno; flaga --server
src/app.rs       interfejs egui: panel boczny, panele, synchronizacja po stronie klienta
src/server.rs    serwer axum + WebSocket, stan w pamięci, zapis do workspace.json
src/net.rs       klient sieciowy (wątek, ponawianie połączenia, PIN)
src/protocol.rs  wiadomości JSON klient <-> serwer
src/model.rs     typy plików, walidacja nazw i pociągnięć, limity
src/ot.rs        transformacja operacyjna tekstu (diff, apply, transform)
src/layout.rs    drzewo paneli, reguła maks. siatki 2×2
src/paint.rs     raster 2000×1400 (tiny-skia), pociągnięcia, zoom i przesuwanie
src/graph.rs     wykresy funkcji
src/expr.rs      parser wyrażeń (bez eval)
src/calc.rs      kalkulator
src/jsnum.rs     formatowanie liczb zgodne z JavaScriptem
src/theme.rs     kolory i styl
build.rs         osadza ikonę w pliku .exe (Windows)
tests/session.rs test integracyjny: prawdziwy serwer i dwóch klientów
```

### Jak działa synchronizacja tekstu

1. Każda zmiana to operacja: „zamień znaki `[od, do)` na tekst".
2. Klient wysyła naraz jedną niepotwierdzoną operację razem z numerem wersji, na której się opiera.
3. Serwer przekształca ją względem operacji, które zapisał w międzyczasie, stosuje i rozsyła
   pozostałym z nowym numerem wersji. Nadawcy odsyła potwierdzenie.
4. Klient, odbierając cudzą operację, przekształca ją względem własnej niepotwierdzonej oraz
   jeszcze niewysłanych zmian, i dopiero wtedy stosuje, przesuwając kursor.
5. Wszystkie wiadomości serwera idą jednym uporządkowanym kanałem, więc klient zawsze widzi cudzą
   wersję N przed własnym potwierdzeniem wersji N+1. Dzięki temu dokumenty nie rozjeżdżają się.

### Protokół

Wiadomości to JSON z polem `type` (kebab-case), np. `text-op`, `paint-part`, `paint-stroke`,
`graph-content-change`, `open-file`, `rename-file`, `delete-file`. Po połączeniu serwer wysyła
`files-state` z pełnym stanem. PIN jest przekazywany w adresie połączenia: `ws://host:3000/ws?pin=…`.
