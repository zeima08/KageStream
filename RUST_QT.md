# KageStream Rust + Qt

La version Rust + Qt couvre désormais les fonctions principales de KageStream
(capture, téléchargements YouTube et musicaux, listes locales, dépendances,
journal, aperçu en direct et en-têtes HTTP) et est distribuée sous forme
d’AppImage Linux. La version Python/GTK reste fournie pour Windows et macOS en
attendant leurs paquets Rust/Qt.

## Lancer la version Rust + Qt

Prérequis : Rust (cargo), Qt 6 avec `QtDeclarative` et `QtMultimedia`. Les
outils externes (FFmpeg, FFprobe, Streamlink, yt-dlp, Deno et aria2c) sont
détectés au démarrage et peuvent être installés depuis l’assistant de premier
lancement ou depuis la page Outils.

```sh
./scripts/run-rust-qt.sh
```

Le script utilise Qt trouvé dans `.tools/Qt`, `KAGESTREAM_QT_ROOT` ou le
`PATH`. Les chemins d’outils peuvent être forcés avec
`KAGESTREAM_STREAMLINK`, `KAGESTREAM_FFMPEG`, `KAGESTREAM_FFPROBE`,
`KAGESTREAM_YTDLP` et `KAGESTREAM_ARIA2C`.
Le dossier des listes locales peut être forcé avec `KAGESTREAM_PLAYLIST_DIR`.
Le dossier d’installation des outils peut être forcé avec `KAGESTREAM_TOOL_DIR`
(par défaut : dossier de données utilisateur de KageStream).

## Dépendances au démarrage

Au premier chargement de l’état, KageStream vérifie la présence de FFmpeg,
FFprobe, Streamlink, yt-dlp, d’un runtime JavaScript (Deno, Node, QuickJS ou
Bun) et d’aria2c. S’il en manque, un dialogue récapitule les outils absents et
propose de les installer en une fois, de les installer séparément depuis la
page Outils, ou de continuer plus tard.

- **yt-dlp, Deno, FFmpeg/FFprobe et Streamlink** sont installés dans le dossier
  d’outils utilisateur à partir des archives officielles, avec vérification
  SHA-256 lorsqu’elle est publiée.
- **aria2** utilise l’archive Windows officielle, Homebrew sur macOS, ou le
  gestionnaire de paquets Linux détecté (`pacman`, `apt-get`, `dnf`, `zypper`
  ou `apk`). Sur Linux, `pkexec` peut demander une autorisation administrateur.
  À défaut, la commande manuelle adaptée est indiquée.
- La page Outils reste disponible pour mettre à jour ou réinstaller chaque
  binaire.

## Détection automatique des sources et en-têtes

Le lien saisi dans la page Capturer est analysé automatiquement après une
courte temporisation. Le test réel essaie Streamlink (flux résolu via
`--stream-url`) puis FFmpeg direct (FFprobe/FFmpeg), d’abord avec les en-têtes
demandés ou par défaut, puis avec un profil de secours navigateur.

Le profil automatique ajoute un User-Agent navigateur, `Accept-Language`, ainsi
qu’un `Referer` et un `Origin` déduits du domaine du lien. Les en-têtes saisis
manuellement restent prioritaires. Twitch conserve le User-Agent de Streamlink
sauf remplacement explicite. Le moteur et le profil retenus sont réutilisés
pour l’enregistrement, et le journal indique « En-têtes HTTP automatiques
appliqués » lorsque le secours a servi.

## Construire les paquets Linux

```sh
KAGESTREAM_QT_ROOT=/chemin/vers/Qt/6.13.0/gcc_64 ./scripts/build-rust-appimage.sh
```

Le script construit le binaire release, embarque le runtime Qt (QML, plugins,
Qt Multimedia et bibliothèques partagées), puis produit :

```
dist/rust-qt/KageStream-Rust-Qt-<version>-x86_64.AppImage
dist/rust-qt/KageStream-Rust-Qt-<version>-x86_64-portable.tar.gz
```

`appimagetool` est téléchargé et vérifié par SHA-256 s’il n’est pas déjà
disponible.

Le runtime embarque aussi `libselinux.so.1` et `libpcre2-8.so.0`, requises par
Qt Network/QML et pas toujours présentes sur les distributions minimales.

L’AppImage standard nécessite FUSE 2 pour être montée. Si le lancement échoue
avec une erreur `fuse: device not found`, deux solutions :

```sh
# 1. Extraction + exécution, sans FUSE
APPIMAGE_EXTRACT_AND_RUN=1 ./KageStream-Rust-Qt-<version>-x86_64.AppImage

# 2. Installer FUSE 2 puis relancer l’AppImage normalement
# Arch/CachyOS : sudo pacman -S fuse2
# Debian/Ubuntu : sudo apt install libfuse2
```

L’archive portable ne dépend pas de FUSE :

```sh
tar -xzf KageStream-Rust-Qt-<version>-x86_64-portable.tar.gz
./KageStream-Rust-Qt-<version>/AppRun
```

## Déjà porté

- capture Streamlink, IPTV/HLS et FFmpeg direct ;
- captures parallèles, Stop, reconnexion automatique avec fusion des segments ;
- programmation horaire (début/fin, passage de minuit) et test de lien ;
- test automatique des sources à la saisie et choix réel du moteur
  Streamlink/FFmpeg, avec repli en cas d’échec ;
- vérification de santé FFmpeg, choix de remux et conversion après capture ;
- découpe rapide d’un enregistrement terminé, avec durée totale, validation des
  bornes et fichier `_coupe` séparé ;
- aperçu de la chaîne pendant l’enregistrement, avec retour au direct ;
- en-têtes HTTP personnalisés, appliqués à Streamlink et FFmpeg, avec
  remplacement des valeurs par défaut, profil navigateur automatique
  (User-Agent, Referer, Origin) et masquage dans le journal ;
- téléchargements YouTube/Dailymotion via yt-dlp : vidéo, playlist, live,
  résolution, conteneur, sous-titres, métadonnées, miniatures, cookies
  navigateur, progression, arrêt et relance anti-robot avec cookies, analyse
  préalable d’un lien (titre, chaîne, résolution, langues de sous-titres) ;
- téléchargements musicaux YouTube Music, SoundCloud et Bandcamp : analyse
  yt-dlp, sélection des pistes, conversion/qualité, métadonnées et pochette,
  rangement `Artiste / Album /`, file d’attente séquentielle et arrêt ;
- listes locales M3U, M3U8 et XSPF : détection à côté de l’application,
  groupes, titres, recherche, sélection et lancement d’une capture ou
  préparation dans la page Capturer ;
- assistant de premier lancement pour détecter et installer les dépendances ;
- installation de yt-dlp, Deno, FFmpeg/FFprobe, Streamlink et aria2 depuis la
  page Outils : téléchargement HTTPS via `curl`, vérification SHA-256 officielle,
  extraction des archives, validation des binaires et détection immédiate des
  outils ;
- thème sombre Qt Quick Controls Fusion avec palette ardoise, accents bleus,
  cartes adoucies et icônes de navigation SVG ;
- AppImage Linux autoportante : binaire Rust release, runtime Qt/QML,
  Qt Multimedia et lanceur `AppRun` ;
- journal technique, détection des outils et API locale utilisée par QML.

## Reste à porter

- empaquetage Windows/macOS de la version Rust + Qt.

## Architecture

- `src/capture.rs` : gestionnaire de captures, processus, reconnexion,
  finalisation et santé ;
- `src/headers.rs` : analyse et fusion des en-têtes HTTP ;
- `src/tools.rs` : détection des outils et construction des commandes ;
- `src/server.rs` : API HTTP locale et service des fichiers QML ;
- `qml/Main.qml` : interface Qt/QML ;
- `src/main.rs` : démarrage du serveur et du runtime QML.
