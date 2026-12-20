# Zmenšovač

Aplikácia pre Windows a macOS, ktorá nájde videá v zvolenom priečinku, prekóduje ich do H.265 (HEVC)
pomocou grafickej karty a bezpečne nahradí originály menšími súbormi. Všetko beží lokálne, videá
neopúšťajú počítač.

**Stav: vo vývoji (Fáza 1).** Zatiaľ iba Windows, overené s NVIDIA NVENC. Nie je to hotový produkt –
skúšaj na kópiách videí.

Úplná špecifikácia je v [SPEC.md](SPEC.md). Logika vychádza z overeného skriptu
[prekoduj-videa.ps1](prekoduj-videa.ps1).

## Ako to chráni originály

- Nové video sa zapisuje do dočasného súboru `názov.hevcpart.mov`.
- Originál sa zmaže až po kontrole: ffmpeg skončil bez chyby, nový súbor sa dá prečítať, je v HEVC,
  sedí dĺžka (rozdiel najviac 1,5 s) a je aspoň o 10 % menší.
- Výmena: originál sa odloží ako `názov.hevcorig.mov`, nové video dostane pôvodný názov a dátumy,
  až potom sa odložený originál zmaže.
- Po prerušení (výpadok prúdu, odpojený disk) sa pri ďalšom hľadaní nedokončené súbory zmažú
  a odložené originály vrátia.

## Vývoj

Potrebné: [Rust](https://rustup.rs), [Node.js](https://nodejs.org), na Windowse Microsoft C++ Build Tools
a nainštalovaný ffmpeg (`winget install Gyan.FFmpeg`).

```powershell
npm install
.\scripts\fetch-ffmpeg.ps1     # skopíruje ffmpeg a ffprobe do src-tauri/binaries
npm run tauri dev              # spustí aplikáciu
```

Testy jadra (generujú si vlastné testovacie videá):

```powershell
cd src-tauri
cargo test
```

Technológie: Tauri 2, jadro v Ruste, rozhranie v React + TypeScript, ffmpeg a ffprobe ako sidecar,
pamäť analýzy v SQLite.

## Licencia

[GPL-3.0-or-later](LICENSE). Aplikácia spúšťa ffmpeg ako samostatný program; ffmpeg má vlastnú licenciu
(zostava s x265 je pod GPL).
