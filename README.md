<p align="center"><img src="assets/logo.svg" width="120" alt="ShrinkMyVideos logo"></p>

# ShrinkMyVideos

**English** · [Slovensky](#slovensky)

A desktop app for Windows and macOS that finds videos in a folder you choose, re-encodes them to
H.265 (HEVC) on your graphics card and safely replaces the originals with smaller files. Everything
runs locally; your videos never leave your computer.

**Status: early test version.** Verified on Windows with NVIDIA NVENC; macOS (Apple Silicon,
VideoToolbox) builds and passes the automated tests. This is not a finished product yet – try it on
copies of your videos.

## Install

Download the installer from the [Releases](https://github.com/Christian-Marusak/shrinkmyvideos/releases)
page. ffmpeg is included; nothing else needs to be installed.

- **Windows 10/11 (64-bit):** run `ShrinkMyVideos_…_x64-setup.exe`. The installer is not signed yet,
  so Windows may show "Windows protected your PC" – click **More info → Run anyway**.
- **macOS 11 or newer, Apple Silicon:** open `ShrinkMyVideos_…_aarch64.dmg` and drag the app to
  Applications. The app is not signed yet, so the first time go to **System Settings → Privacy &
  Security** and click **Open Anyway**. Intel Macs are not supported by this build.

The full specification is in [SPEC.md](SPEC.md) (in Slovak). The logic is based on a field-tested
script, [prekoduj-videa.ps1](prekoduj-videa.ps1), which shrank 808 videos from 1.21 TB to 154 GB
without losing data.

## How it protects your originals

- The new video is written to a temporary file, `name.hevcpart.mov`.
- An original is deleted only after the new video passes every check: ffmpeg finished without an
  error, the new file is readable, it is HEVC, its length matches (at most 1.5 s difference) and it
  is at least 10 % smaller.
- The swap: the original is set aside as `name.hevcorig.mov`, the new video gets the original name
  and dates, and only then is the set-aside original deleted.
- After an interruption (power cut, unplugged drive), the next scan deletes unfinished files and
  puts set-aside originals back.
- By default nothing is deleted: the new video is saved next to the original as `name_HEVC.mov`.

## Encoding rules

- You choose the encoder: NVIDIA NVENC, AMD AMF, Intel Quick Sync, Apple VideoToolbox (Apple Silicon
  Macs) or the processor (x265). Only the ones that actually work on your computer are offered; a
  graphics card is recommended.
- 10-bit sources stay 10-bit (HEVC Main10), 8-bit sources go to Main.
- `.mov` stays `.mov` with audio untouched, `.mp4` stays `.mp4`, other containers go to `.mp4`.
- Videos that are already HEVC or AV1 are not offered. Videos with a low bitrate are offered but not
  pre-selected, because they usually do not shrink.
- System and cache folders are skipped (Recycle Bin, Premiere previews and media cache, macOS `._*`
  files).

## Development

Requirements: [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 20.19+ or 22.12+ and ffmpeg. On Windows also
Microsoft C++ Build Tools (`winget install Gyan.FFmpeg` for ffmpeg); on macOS the Xcode Command Line
Tools (`xcode-select --install`) and `brew install ffmpeg`.

Windows:

```powershell
npm install
.\scripts\fetch-ffmpeg.ps1     # copies ffmpeg and ffprobe into src-tauri/binaries
npm run tauri dev              # runs the app
```

macOS:

```sh
npm install
./scripts/fetch-ffmpeg.sh      # copies ffmpeg and ffprobe into src-tauri/binaries
npm run tauri dev              # runs the app
```

Core tests (they generate their own test videos):

```powershell
cd src-tauri
cargo test
```

Built with Tauri 2, a Rust core, a React + TypeScript interface, ffmpeg and ffprobe as sidecars, and
SQLite for the analysis cache. The interface is available in Slovak and English and follows the
system language.

## License

[GPL-3.0-or-later](LICENSE). The app runs ffmpeg as a separate program; ffmpeg has its own license
(builds that include x265 are GPL).

---

## Slovensky

Aplikácia pre Windows a macOS, ktorá nájde videá v zvolenom priečinku, prekóduje ich do H.265 (HEVC)
pomocou grafickej karty a bezpečne nahradí originály menšími súbormi. Všetko beží lokálne, videá
neopúšťajú počítač.

**Stav: skorá testovacia verzia.** Overené na Windowse s NVIDIA NVENC; na macOS (Apple Silicon,
VideoToolbox) sa aplikácia zostaví a prejde automatickými testami. Nie je to hotový produkt – skúšaj
na kópiách videí.

### Inštalácia

Inštalátor stiahni zo stránky [Releases](https://github.com/Christian-Marusak/shrinkmyvideos/releases).
ffmpeg je súčasťou, nič ďalšie netreba inštalovať.

- **Windows 10/11 (64-bit):** spusti `ShrinkMyVideos_…_x64-setup.exe`. Inštalátor zatiaľ nie je
  podpísaný, preto Windows môže zobraziť „Windows chránil váš počítač“ – klikni na **Ďalšie informácie
  → Spustiť aj tak**.
- **macOS 11 a novší, Apple Silicon:** otvor `ShrinkMyVideos_…_aarch64.dmg` a pretiahni aplikáciu do
  Applications. Aplikácia zatiaľ nie je podpísaná, preto pri prvom spustení choď do **Nastavenia
  systému → Súkromie a bezpečnosť** a klikni na **Otvoriť aj tak**. Macy s procesorom Intel táto
  verzia nepodporuje.

Úplná špecifikácia je v [SPEC.md](SPEC.md). Logika vychádza z overeného skriptu
[prekoduj-videa.ps1](prekoduj-videa.ps1), ktorý zmenšil 808 videí z 1,21 TB na 154 GB bez straty dát.

### Ako to chráni originály

- Nové video sa zapisuje do dočasného súboru `názov.hevcpart.mov`.
- Originál sa zmaže až po kontrole: ffmpeg skončil bez chyby, nový súbor sa dá prečítať, je v HEVC,
  sedí dĺžka (rozdiel najviac 1,5 s) a je aspoň o 10 % menší.
- Výmena: originál sa odloží ako `názov.hevcorig.mov`, nové video dostane pôvodný názov a dátumy,
  až potom sa odložený originál zmaže.
- Po prerušení (výpadok prúdu, odpojený disk) sa pri ďalšom hľadaní nedokončené súbory zmažú
  a odložené originály vrátia.
- Predvolene sa nič nemaže: nové video sa uloží vedľa originálu ako `názov_HEVC.mov`.

### Pravidlá kódovania

- Enkóder si vyberieš: NVIDIA NVENC, AMD AMF, Intel Quick Sync, Apple VideoToolbox (Macy s Apple
  Silicon) alebo procesor (x265). Ponúknu sa iba tie, ktoré na počítači naozaj fungujú; odporúčaná
  je grafická karta.
- 10-bitové zdroje ostávajú 10-bitové (HEVC Main10), 8-bitové idú do Main.
- `.mov` ostáva `.mov` so zvukom bez zmeny, `.mp4` ostáva `.mp4`, ostatné idú do `.mp4`.
- Videá, ktoré už sú v HEVC alebo AV1, sa neponúkajú. Videá s nízkym dátovým tokom sa ponúknu, ale
  nie sú zaškrtnuté, lebo sa zvyčajne nezmenšia.
- Systémové a cache priečinky sa vynechávajú (Kôš, náhľady a cache Premiere, súbory `._*` z Macu).

### Vývoj

Potrebné: [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 20.19+ alebo 22.12+ a ffmpeg. Na Windowse navyše
Microsoft C++ Build Tools (ffmpeg cez `winget install Gyan.FFmpeg`); na macOS Xcode Command Line Tools
(`xcode-select --install`) a `brew install ffmpeg`.

Windows:

```powershell
npm install
.\scripts\fetch-ffmpeg.ps1     # skopíruje ffmpeg a ffprobe do src-tauri/binaries
npm run tauri dev              # spustí aplikáciu
```

macOS:

```sh
npm install
./scripts/fetch-ffmpeg.sh      # skopíruje ffmpeg a ffprobe do src-tauri/binaries
npm run tauri dev              # spustí aplikáciu
```

Testy jadra (generujú si vlastné testovacie videá):

```powershell
cd src-tauri
cargo test
```

Technológie: Tauri 2, jadro v Ruste, rozhranie v React + TypeScript, ffmpeg a ffprobe ako sidecar,
pamäť analýzy v SQLite. Rozhranie je v slovenčine a angličtine podľa jazyka systému.

### Licencia

[GPL-3.0-or-later](LICENSE). Aplikácia spúšťa ffmpeg ako samostatný program; ffmpeg má vlastnú licenciu
(zostava s x265 je pod GPL).
