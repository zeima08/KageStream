# KageStream

KageStream est une application **Rust + Qt 6** pour enregistrer des lives,
capturer des flux réseau et télécharger des vidéos ou de la musique sans
composer manuellement les commandes Streamlink, yt-dlp, FFmpeg ou aria2.

L’interface Qt/QML est empaquetée avec son propre runtime Qt. Les outils externes
sont détectés au démarrage et peuvent être installés depuis l’application.

## Téléchargements

Les versions publiées sont disponibles sur la page
[**Releases**](https://github.com/zeima08/KageStream/releases) :

- `KageStream-Rust-Qt-0.11.0-x86_64.AppImage` — Linux ;
- `KageStream-Rust-Qt-0.11.0-x86_64-portable.tar.gz` — Linux sans FUSE ;
- `KageStream-Rust-Qt-0.11.0-Windows-x86_64.zip` — Windows x64 ;
- `KageStream-Rust-Qt-0.11.0-macOS-arm64.dmg` — macOS 14.4+ Apple Silicon,
  ajouté automatiquement après la publication de la release ;
- `SHA256SUMS` — sommes des fichiers de la release.

L’AppImage Linux a besoin de FUSE 2. En cas d’erreur `fuse: device not found` :

```sh
APPIMAGE_EXTRACT_AND_RUN=1 ./KageStream-Rust-Qt-0.11.0-x86_64.AppImage
```

L’AppImage utilise les bibliothèques OpenGL/EGL du système (`libegl1`,
`libgl1`).

L’archive portable ne dépend pas de FUSE :

```sh
tar -xzf KageStream-Rust-Qt-0.11.0-x86_64-portable.tar.gz
./KageStream-Rust-Qt-0.11.0/AppRun
```

## Fonctionnalités

- capture Streamlink, IPTV/HLS, DASH, MPEG-TS et FFmpeg direct, avec débit vidéo 12 000 ou 20 000 kb/s ;
- captures parallèles, arrêt individuel, reconnexion automatique et fusion des
  segments ;
- programmation horaire des enregistrements, avec plusieurs créneaux sur la même chaîne ;
- test automatique des sources à la saisie : Streamlink, puis FFmpeg direct ;
- en-têtes HTTP personnalisés et profil navigateur de secours automatique
  (User-Agent, Referer, Origin) ;
- aperçu de la chaîne en cours d’enregistrement ;
- vérification de santé, remux et conversion après capture ;
- découpe rapide d’un enregistrement ;
- téléchargements YouTube/Dailymotion avec yt-dlp : qualités, sous-titres,
  métadonnées, miniatures, cookies navigateur et reprise des téléchargements ;
- choix d’une ou plusieurs pistes audio quand YouTube, Arte ou le flux de
  capture propose plusieurs langues ;
- téléchargements musicaux YouTube Music, SoundCloud et Bandcamp ;
- listes locales M3U/M3U8/XSPF ;
- détection et installation de FFmpeg/FFprobe, Streamlink, yt-dlp, Deno et
  aria2 ;
- journal technique, API locale et dépannage intégré.

## Dépendances

Au démarrage, un dialogue vérifie FFmpeg, FFprobe, Streamlink, yt-dlp, un runtime
JavaScript et aria2c. Il propose d’installer les outils manquants :

- **Linux** : téléchargements officiels pour FFmpeg/Streamlink/yt-dlp/Deno ;
  aria2 via le gestionnaire de paquets de la distribution ;
- **Windows** : archives officielles, dont l’archive Windows d’aria2 ;
- **macOS** : builds statiques pour FFmpeg/FFprobe, archives officielles pour
  yt-dlp/Deno, Homebrew pour Streamlink et aria2.

## Lancer depuis les sources

Prérequis : Rust et un runtime Qt 6 avec QtDeclarative et QtMultimedia.

```sh
./scripts/get-qt.sh
./scripts/run-rust-qt.sh
```

Le script utilise le runtime Qt de `.tools/Qt`, la variable
`KAGESTREAM_QT_ROOT` ou le `PATH`. Les chemins des outils peuvent être forcés avec
`KAGESTREAM_FFMPEG`, `KAGESTREAM_FFPROBE`, `KAGESTREAM_STREAMLINK`,
`KAGESTREAM_YTDLP` et `KAGESTREAM_ARIA2C`.

## Construire les paquets

- **Linux** : `./scripts/get-qt.sh` puis `./scripts/build-rust-appimage.sh`
- **Windows** : `./scripts/get-qt-windows.ps1` puis
  `./scripts/build-rust-qt-windows.ps1`
- **macOS arm64** : `./scripts/get-qt-macos.sh` puis
  `./scripts/build-rust-qt-macos.sh`

Les sorties sont écrites dans `dist/rust-qt/`. Les scripts téléchargent et
vérifient les modules Qt 6.13.0 officiels avant de construire les paquets.

## Développement

```sh
cargo test --lib
cargo clippy --all-targets -- -D warnings
cargo check --target x86_64-pc-windows-gnu
cargo check --target aarch64-apple-darwin
```

La CI GitHub exécute les tests Rust, Clippy, les compilations croisées et les
constructions de paquets Windows/macOS. Le détail de l’architecture, des
dépendances et de la publication des releases est dans
[RUST_QT.md](RUST_QT.md).

## Licence

KageStream est distribué sous licence GPL-3.0-or-later.
