# Journal des modifications de KageStream

Toutes les évolutions importantes de KageStream sont répertoriées dans ce fichier.

Le format s’inspire de [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/). Les versions historiques 0.1 à 0.5 ne possédaient pas de date connue ; elles sont conservées sans en inventer.

## [Unreleased]

### Ajouté

- **Programmation multi-créneaux** : la page Capturer permet d’ajouter plusieurs heures de début et de fin sur la même chaîne. Chaque créneau lance une capture programmée distincte, avec un nom de fichier unique.
- **Choix des pistes audio** : si un flux de capture, une vidéo YouTube ou une source Arte propose plusieurs langues, l’interface liste les pistes et permet d’en garder une ou plusieurs. Streamlink reçoit `--hls-audio-select`, FFmpeg ne mappe que les pistes retenues, et yt-dlp utilise les langues choisies (`--audio-multistreams` et conteneur MKV si plusieurs langues).

### Modifié

- **Débit vidéo de capture** : l’enregistrement n’utilise plus la copie de flux. La vidéo est encodée en H.264 CBR à **12 000 kb/s** par défaut, avec un choix dans la page Capturer entre **12 000** et **20 000 kb/s**. L’audio et les sous-titres restent copiés. FFmpeg devient nécessaire pour démarrer une capture, y compris via Streamlink. Les conversions après capture reprennent le même débit. Les réglages de capture ne sont pas persistés d’une session à l’autre, comme auparavant.

### Corrigé

- **Téléchargements YouTube Music** : une piste n’est plus considérée comme réussie si yt-dlp n’écrit aucun fichier. Les index de playlist en double sont rendus uniques, une URL de lecture est reconstruite depuis l’identifiant quand elle manque, le nom de fichier inclut cet identifiant, `--no-overwrites` ne fait plus passer une piste déjà présente pour un succès silencieux, une piste en échec est retentée une fois, et l’album passe en erreur si une piste sélectionnée a échoué.

## [0.11.0] - 2026-12-27

### Ajouté

- **Noyau Rust + interface Qt/QML** : nouveau binaire `kagestream-rs` (`Cargo.toml`, `src/`) et interface `qml/Main.qml`. Le cœur capture est porté (Streamlink, IPTV/HLS, FFmpeg direct, reconnexion avec fusion des segments, arrêt, santé FFmpeg, remux et conversion) ; le lancement de développement se fait avec `scripts/run-rust-qt.sh`.
- **Aperçu de la chaîne pendant l’enregistrement** dans l’interface Rust + Qt : le bouton « Voir la chaîne » lit le fichier TS en cours d’écriture avec Qt Multimedia et revient au direct quand le fichier grandit.
- **En-têtes HTTP personnalisés** dans la page Capturer : un en-tête `Nom: valeur` par ligne est transmis à Streamlink (`--http-header`) et à FFmpeg (`-headers`), remplace les valeurs par défaut (`User-Agent`, `Accept`) sans tenir compte de la casse et reste masqué dans le journal technique. Twitch conserve son User-Agent par défaut sauf remplacement explicite.
- **Détection des outils et API locale** (`src/tools.rs`, `src/server.rs`) : chemins Streamlink/FFmpeg/FFprobe surchargeables par `KAGESTREAM_*`, état et journal exposés à QML par une API HTTP liée à `127.0.0.1`.
- **Programmation et test de lien** dans l’interface Rust + Qt : heures de début/fin `HH:MM` ou `HH:MM:SS` avec passage de minuit, annulation d’une capture programmée, et test du lien avec les en-têtes HTTP saisis via `POST /api/test`.
- **Découpe d’une capture terminée** dans l’interface Rust + Qt : durée totale via FFprobe, bornes `HH:MM:SS` / `MM:SS` / secondes, validation côté API, et copie de flux sans réencodage vers un fichier `_coupe` séparé.
- **Téléchargements YouTube / Dailymotion dans l’interface Rust + Qt** : nouveau module `src/youtube.rs`, page QML dédiée, commandes yt-dlp (vidéo, playlist, live, live depuis le début), choix résolution/conteneur/sous-titres/métadonnées/miniature, cookies navigateur, relance automatique en cas de blocage anti-robot, progression, arrêt, suppression et journal.
- **Téléchargements musicaux dans l’interface Rust + Qt** : nouveau module `src/music.rs` et page QML Musique pour YouTube Music, SoundCloud et Bandcamp. Analyse via `yt-dlp --dump-single-json`, sélection des pistes, formats et qualité audio, métadonnées/pochette, rangement `Artiste / Album /`, file d’attente séquentielle, cookies navigateur, relance anti-robot, progression, arrêt et journal.
- **Listes locales M3U/M3U8/XSPF dans l’interface Rust + Qt** : nouveau module `src/playlists.rs`, page QML Listes, lecture des titres/groupes/URLs relatives ou absolues, déduplication, recherche, sélection et lancement d’une capture ou préparation dans la page Capturer. Le dossier analysé par défaut est celui de l’application, ou `KAGESTREAM_PLAYLIST_DIR`.
- **Installation de yt-dlp et Deno dans l’interface Rust + Qt** : nouveau module `src/deps.rs`, boutons dans la page Outils, téléchargement HTTPS via `curl`, vérification SHA-256 officielle, extraction du binaire Deno depuis l’archive ZIP, validation par `--version`, installation dans le dossier d’outils utilisateur (`KAGESTREAM_TOOL_DIR` possible) et détection immédiate des outils. FFmpeg/FFprobe et Streamlink restent à installer manuellement pour l’instant.
- **Installation de FFmpeg et FFprobe dans l’interface Rust + Qt** : récupération de la dernière release BtbN via l’API GitHub, sélection de l’archive correspondant à la plateforme, vérification SHA-256, extraction et validation des deux binaires (`-version`), installation dans le dossier d’outils et redétection immédiate. Les builds macOS Apple Silicon figés de Martin Riedl sont également gérés. Streamlink reste à installer manuellement.
- **Installation de Streamlink dans l’interface Rust + Qt** : AppImage officielle sous Linux avec lanceur et cache d’extraction dédié, build portable ZIP sous Windows, vérification SHA-256 de l’asset GitHub, validation par `--version` et détection immédiate. Sous macOS, Streamlink est installé via Homebrew.
- **Analyse des liens YouTube / Dailymotion dans l’interface Rust + Qt** : `POST /api/youtube/analyze`, récupération du titre, de la chaîne, du type (vidéo/live), de la résolution maximale, des langues de sous-titres manuels/automatiques et des tags via `yt-dlp --dump-single-json`. Le titre préremplit le nom du fichier et la liste des sous-titres est mise à jour dynamiquement.
- **AppImage Linux Rust + Qt** : nouveau script `scripts/build-rust-appimage.sh` qui construit le binaire release, embarque le runtime Qt/QML et Qt Multimedia, génère le lanceur `AppRun`, télécharge/vérifie `appimagetool` et produit `KageStream-Rust-Qt-<version>-x86_64.AppImage`. L’AppImage a été exécutée hors écran et son `--self-test` passe.
- **Icônes de navigation dans l’interface Rust + Qt** : sept icônes SVG (capture, captures, YouTube, musique, listes, journal, outils) sont servies par l’API locale et affichées dans le menu latéral ; le logo KageStream est ajouté dans la barre de titre. Les icônes suivent la couleur du thème via `Button.icon`.
- **Nouveau thème de l’interface Rust + Qt** : passage au style Qt Quick Controls Fusion avec palette sombre ardoise, accent bleu, cartes adoucies, barre latérale et en-tête assombris, et correction de l’espace vide de la page Outils.
- **Assistant de dépendances au démarrage** : KageStream détecte FFmpeg, FFprobe, Streamlink, yt-dlp, le runtime JavaScript et aria2c, puis propose d’installer les outils manquants en une fois ou un par un. Ajout de l’installation d’aria2 sur Linux (gestionnaire de paquets détecté via `pkexec`), macOS (Homebrew) et Windows (archive officielle), avec remontée d’erreur et commande manuelle lorsque l’installation automatique n’est pas possible.
- **Détection automatique des sources et en-têtes de secours** : le lien de capture est testé automatiquement à la saisie ; Streamlink est réellement résolu via `--stream-url`, puis FFmpeg direct sert de repli. En cas de refus, KageStream réessaie avec un profil navigateur automatique (User-Agent, `Accept-Language`, Referer et Origin dérivés du domaine), sans écraser les en-têtes personnalisés. Le moteur et les en-têtes retenus sont réutilisés pour l’enregistrement et signalés dans le journal.
- **Archive portable Linux sans FUSE** : le script de build produit aussi `KageStream-Rust-Qt-<version>-x86_64-portable.tar.gz`, qui s’extrait et se lance via `AppRun` sans dépendre de FUSE 2. Utile quand l’AppImage échoue avec `fuse: device not found` ; le mode `APPIMAGE_EXTRACT_AND_RUN=1` reste également documenté.
- **Publication GitHub des paquets Rust + Qt** : le workflow Release construit et teste les paquets Linux et Windows, puis les joint à la release GitHub. Un workflow dédié vérifie `rustfmt`, les tests Rust, Clippy et la compilation Windows x86_64/macOS arm64.
- **Paquets Rust + Qt Windows et macOS** : nouveau paquet Windows (`KageStream.exe`, runtime Qt/QML et DLL Visual C++ dans un ZIP) et nouveau `KageStream.app` macOS arm64 avec Qt/QML embarqué, signé ad hoc et livré en DMG. Les scripts de téléchargement Qt Windows/macOS vérifient les sommes SHA-1 et les workflows testent les paquets avant publication.

### Corrigé

- **Démarrage de l’AppImage Rust + Qt** : `libselinux.so.1` et `libpcre2-8.so.0` sont désormais embarquées dans le runtime. Cela corrige l’erreur `qml: error while loading shared libraries: libselinux.so.1: cannot open shared object file` rencontrée sur une distribution sans `libselinux`.
- **Compilation Rust multiplateforme** : les constantes de signaux et la dépendance `libc` sont désormais limitées à Unix. `cargo check` réussit pour Windows x86_64 et macOS arm64, en plus de Linux.
- **Releases GitHub et runners macOS** : le DMG macOS Rust/Qt ne bloque plus la publication de la release. Le workflow **Build macOS Rust + Qt** se déclenche automatiquement après une release réussie pour construire le DMG, l’ajouter et recalculer `SHA256SUMS`. En cas de manque de runner macOS, la release Linux/Windows reste disponible et le workflow peut être relancé manuellement avec l’entrée `release_tag`. Il ne se déclenche plus sur `main`/les pull requests.
- **Extraction Qt en CI** : `scripts/get-qt.sh` utilise désormais `bsdtar` (`libarchive-tools`) en priorité pour préserver les liens symboliques des archives Qt ; `7z` refusait certains liens « dangereux » comme `libQt6DBus.so`.
- **Dépendances multimédias de l’AppImage Linux** : les bibliothèques FLAC, Ogg, Opus, PulseAudio, sndfile, VA-API et Vorbis sont embarquées dans le runtime Qt. Le job de release installe aussi les bibliothèques OpenGL/EGL nécessaires au test QML hors écran sur le runner Ubuntu.

### Supprimé

- **Application Python/GTK** : le code Python, les tests, les scripts de build PyInstaller, les workflows CI et les paquets Python sont retirés. KageStream est désormais distribué uniquement en Rust + Qt pour Linux, Windows et macOS.

## [0.10.0] - 2026-12-09

> La version 0.9.0 n'a jamais été publiée (release annulée) : ses évolutions sont reprises ici, avec le paquet macOS.

### Ajouté

- **Paquet macOS expérimental** (Apple Silicon, macOS 15 « Sequoia » ou plus récent) : `KageStream.app` construit avec PyInstaller (`kagestream-macos.spec`, mode onedir, identifiant `io.github.zeima08.kagestream`, `LSMinimumSystemVersion` 15.0) puis livré dans un `.dmg` (`KageStream-macOS-arm64.dmg`, avec un raccourci vers Applications). `scripts/build-macos.sh` fabrique l'icône `.icns` à partir de `kagestream.png` (sips + iconutil), prépare le venv avec PyInstaller 6.22.3 et crée le `.dmg` avec `hdiutil` ; le nom du `.dmg` et la version sont paramétrables pour une future release. Le `.dmg` est maintenant joint aux releases.
- **Workflow `Build macOS DMG`** (`.github/workflows/build-macos.yml`, runner `macos-15`) : construit le `.dmg`, puis `scripts/smoke-test-macos.sh` le monte, vérifie la signature (`codesign --verify --deep --strict`), l'architecture, les versions minimales de macOS des bibliothèques, lance `--self-test` puis un démarrage normal qui doit rester en vie 15 secondes, et publie le `.dmg` et des captures d'écran en artefacts. Cette vérification ne remplace pas un essai sur un vrai Mac.
- **Streamlink embarqué dans le .app macOS** : `build-macos.sh` installe Streamlink 8.6.3 (version figée) dans le venv de build, `kagestream-macos.spec` embarque ses modules, ses plugins et ses métadonnées, et la nouvelle option interne `KageStream --run-streamlink …` lance sa ligne de commande (`streamlink_cli.main:main`, son point d'entrée officiel). Comme le reste du code lance un exécutable `streamlink`, KageStream écrit dans son dossier d'outils un petit lanceur `streamlink` qui relaie vers l'app ; il est réécrit si l'app change de place. Le bouton d'installation de Streamlink sous macOS parle de « Streamlink embarqué » (plus d'AppImage). Le test de fumée vérifie `--run-streamlink --version` et la reconnaissance d'une URL Twitch.
- **FFmpeg et FFprobe pour macOS arm64** depuis **Outils → Dépendances** : builds statiques de Martin Riedl (ffmpeg.martin-riedl.de, signés Developer ID par leur auteur), version 9.1 figée dans le code avec les sommes SHA-256 des deux archives, vérifiées avant extraction. Le workflow macOS fait ce téléchargement pour de vrai et lance les binaires.
- **Outils Homebrew détectés sous macOS** : `/opt/homebrew/bin` puis `/usr/local/bin` sont fouillés après les emplacements habituels, car une app lancée depuis le Finder n'a pas ces dossiers dans son `PATH`.
- **Téléchargements YouTube en parallèle** : la page YouTube/Dailymotion n'est plus limitée à un seul téléchargement à la fois. Le nouveau paquet `kagestream/youtube/` (`YoutubeDownloadManager`, `YoutubeDownloadJob`, détection des fichiers) lance chaque téléchargement yt-dlp dans son propre thread et, hors Windows, dans son propre groupe de processus (`start_new_session`). Le gestionnaire ne dépend plus de la fenêtre GTK : outils, session de cookies, journal et alertes lui sont injectés. L'arrêt d'une série de téléchargements affiche une seule alerte groupée.
- **Taille en Mo en direct** pendant un téléchargement YouTube, y compris pendant les téléchargements séparés vidéo + audio que yt-dlp fusionne ensuite : les fichiers `Titre [id].fNNN.ext.part` sont additionnés au lieu d'afficher 0,0 Mo jusqu'à la fusion.
- **Modèle `YouTubeSession`** (`kagestream/youtube_session.py`) : le navigateur choisi pour les cookies YouTube vit dans un objet sans GTK, avec des écouteurs notifiés hors verrou et isolés les uns des autres (une exception dans un écouteur ne bloque pas les autres). `ToolsPages` le reçoit par injection, et l'interface repasse sur le fil GTK avec `GLib.idle_add`.
- **Module `kagestream/capture/schedule.py`** : lecture des horaires `HH:MM` / `HH:MM:SS` et calcul de la prochaine occurrence (avec passage de minuit) en fonctions pures, testées sans GTK. Les programmations de capture l'utilisent.
- **Option `--self-test`** (avec `--self-test-report FICHIER`) : vérifie que KageStream démarre vraiment — GTK 3, icône embarquée, fuseaux horaires, fenêtre principale construite, affichée puis fermée — et quitte avec le code 0 ou 1. Le rapport peut être écrit dans un fichier, car l'exécutable Windows n'a pas de console.
- **Intégration continue** : Ruff (`ruff check kagestream --select F401`, installé dans un venv) bloque désormais les imports inutilisés dans le workflow Linux, qui exécute aussi `--self-test` sous Xvfb. Le workflow macOS couvre en plus `schedule`, `YouTubeSession` et le gestionnaire de téléchargements YouTube. Le build Windows lance l'exécutable produit sur le runner (`scripts/smoke-test-windows.ps1`) : `--self-test`, puis un démarrage normal qui doit rester en vie 15 secondes. Ce test est aussi exécuté par le workflow de release. Il ne remplace pas un essai à la main sur un vrai PC Windows : il ne clique pas dans l'interface.
- **Release : le `.dmg` macOS est joint aux releases** : `.github/workflows/release.yml` gagne un job `macos` (runner `macos-15`, `scripts/build-macos.sh` puis `scripts/smoke-test-macos.sh`, version tirée du tag) qui produit `KageStream-<tag>-macOS-arm64.dmg`. Le job de publication attend les trois paquets (Linux, Windows, macOS) et inclut le `.dmg` dans `SHA256SUMS`.

### Modifié

- **Build Windows passé sur MSYS2 UCRT64** : MSYS2 a retiré PyInstaller de l'environnement MINGW64 (`target not found: mingw-w64-x86_64-pyinstaller`), ce qui cassait le build automatique. Le workflow de build, le workflow de release, `build-windows.bat` et le README utilisent maintenant UCRT64 et les paquets `mingw-w64-ucrt-x86_64-*`, avec en plus `python-tzdata`. Le script `build-windows.bat` n'est plus « non vérifié » : la CI le fait tourner sur un runner Windows, construit `KageStream.exe` puis le démarre.
- **Chemin du fichier téléchargé fiable** : le chemin prévu est lu avant le téléchargement grâce à `--print before_dl:KAGESTREAM_TARGET:%(filename)s`, puis le chemin final après déplacement. Le nom du fichier garde le titre de la vidéo (template yt-dlp) ; la recherche dans le dossier ne sert plus que de dernier recours et ne s'attribue pas les fichiers d'un autre téléchargement.
- **Plus de 400 imports inutilisés retirés** (environ 446 lignes) dans `kagestream/`, sans changement de comportement.
- **`kagestream/main.py` ne charge plus GTK au moment de l'import** : GTK n'est importé que pour ouvrir la fenêtre, si bien que `--run-streamlink` démarre sans interface.
- **Workflow du spike macOS retiré** (`spike-macos.yml` et `scripts/spike_macos_gtk.py`), devenus inutiles : le build macOS réel les remplace.

> macOS reste **expérimental et non testé sur du matériel réel**. L'app est signée « ad hoc » seulement (ni Developer ID ni notarisation) : Gatekeeper la bloque tant que tu ne l'as pas autorisée (voir le README). FFmpeg et Streamlink sous macOS n'ont été vérifiés que sur un runner GitHub.

### Corrigé

- **Annuler un téléchargement YouTube avant le lancement de yt-dlp** ne démarre plus le processus : l'annulation et le lancement sont maintenant arbitrés sous le même verrou.
- **Choix du navigateur de cookies** : la liste déroulante relit la session au lieu d'appliquer une valeur périmée, quand des mises à jour arrivent dans le désordre via `GLib.idle_add`.
- **Horloge de Tokyo dans l'exécutable Windows** : sans base de fuseaux horaires (Windows n'en a pas), `ZoneInfo("Asia/Tokyo")` échouait ; le paquet `python-tzdata` est maintenant embarqué.
- **Bouton Streamlink sous macOS** : il ne parlait plus d'« AppImage Streamlink » à tort ; le libellé vient de la fonction `streamlink_install_button_label` (testée sans GTK), inchangée sous Linux et Windows.

## [0.8.0] - 2026-11-15

### Ajouté

- Choix facultatif du navigateur dans **Outils → Dépendances → Session YouTube** pour transmettre ses cookies à yt-dlp lors de l’analyse et du téléchargement des vidéos, lives, playlists et pistes YouTube Music.
- **Forçage automatique des cookies YouTube** : quand yt-dlp est bloqué par « Sign in to confirm you're not a bot », KageStream détecte le blocage dans sa sortie, cherche un navigateur dont le profil existe sur la machine (Firefox, Chrome, Edge, Chromium, Brave, Vivaldi, Opera) et relance automatiquement l’analyse ou le téléchargement avec ses cookies — même si aucune session n’a été sélectionnée dans Outils. Le navigateur retenu devient la session active (visible dans **Session YouTube**). Si le navigateur choisi manuellement ne peut pas être lu (profil verrouillé, trousseau de clés indisponible), la relance essaie un autre navigateur détecté.
- Anti-collision des fichiers de capture : deux captures démarrées avec le même nom ne s’écrasent plus — la seconde devient automatiquement `nom-2.ts`, puis `nom-3.ts`, etc., y compris pour les captures programmées.
- **Routage automatique des replays** : les URL de plateformes de replay publiques gérées par yt-dlp sont reconnues même quand elles sont collées sur la page **Capturer** — KageStream bascule alors vers la page YouTube, qui analyse et télécharge avec yt-dlp. La liste des domaines reconnus reste volontairement non documentée publiquement.
- **Intégration continue réparée et étendue** : le workflow Windows vérifiait encore `dist/GUIStream.exe` (ancien nom du projet) alors que le build produit `KageStream.exe` — l’étape de vérification échouait donc à chaque exécution. Il utilise désormais l’environnement MSYS2 **MINGW64** documenté dans le README (au lieu d’UCRT64), ne lance plus la GUI à la fin du build sur les runners (variable `CI`), et se déclenche à chaque push sur `main` et sur chaque pull request. Nouveau workflow **Tests Linux** : compilation de tous les modules, import de l’interface GTK 3 sans affichage et exécution des tests unitaires à chaque push et pull request. `.gitignore` complété pour `.venv-windows/` créé par le build Windows.

- **Captures multiples en parallèle** : la page **Capturer** (Streamlink/IPTV/FFmpeg direct) n’est plus limitée à un seul enregistrement à la fois. Chaque clic sur **Enregistrer** ou **Programmer** ajoute une nouvelle capture dans son propre thread, sans arrêter les autres. Nouvel onglet **Captures** listant toutes les captures en cours, programmées et terminées, avec statut, santé, durée/taille en direct et actions par ligne (Stop, Vérifier le TS / Remuxer, Ouvrir le dossier, Couper). Plusieurs programmations horaires peuvent aussi coexister.
- **Découpe rapide d’un enregistrement terminé** : bouton « Couper cette vidéo… » sur une capture terminée, avec bornes début/fin (durée totale affichée via FFprobe) et copie de flux sans réencodage vers un nouveau fichier `_coupe`, sans jamais toucher au fichier original.
- La page YouTube/Dailymotion reste inchangée (un seul téléchargement à la fois).
- **Script `build-windows.bat`** remplaçant l’ancien script obsolète (qui référençait encore `guistream.py` et l’ancienne interface à onglets) : construit `KageStream.exe` via PyInstaller depuis un environnement MSYS2 MinGW64 (seule source viable de PyGObject/GTK3 sous Windows, aucun paquet officiel n’existant sur PyPI), embarque Streamlink à côté de l’exécutable, puis le lance directement. Non vérifié sur une vraie machine Windows faute d’en avoir une disponible — voir ROADMAP.

- **Publication automatisée des versions** : un tag `v*` déclenche la construction de l’AppImage Linux et de l’exécutable Windows, puis la création d’une release GitHub contenant les deux binaires et un fichier `SHA256SUMS`. Les utilisateurs téléchargent sans compte ni compilation.
- `appimagetool` est épinglé à la version 1.9.1 avec son empreinte SHA-256 dans `build-linux.sh`, vérifiée à chaque exécution — y compris si le fichier est déjà présent en cache.

### Modifié

- La finalisation d’une capture (vérification du TS, remux, conversion) passe désormais par une file d’attente séquentielle interne : un seul remux/conversion actif à la fois, même si plusieurs captures se terminent en même temps, pour éviter de saturer le CPU. L’enregistrement lui-même reste pleinement parallèle.
- Les décisions « Vérifier le TS / Remuxer directement », « Continuer le remux / Conserver le TS » et le repli MKV, auparavant des boîtes de dialogue bloquantes, sont maintenant des boutons non bloquants sur la ligne de chaque capture dans l’onglet **Captures** — une capture en attente de décision ne gèle plus le suivi des autres captures en cours.
- La logique de capture (construction des commandes Streamlink/FFmpeg, reconnexion automatique, remux, conversion, analyse de santé du TS) est déplacée de `kagestream/app.py` vers le nouveau paquet `kagestream/capture/` (`job.py`, `manager.py`), sur le même principe que le gestionnaire de téléchargements musicaux.
- **Pages Captures et Téléchargements plus fluides** : les rangées ne sont plus détruites et recréées à chaque notification (une par seconde pendant une capture, une par ligne de progression yt-dlp). Une rangée est mise à jour en place — textes, barre de progression — et n’est reconstruite que lorsque son état change réellement. Le focus clavier et le survol ne sont plus perdus en cours de manipulation, et le coût n’augmente plus avec le nombre de tâches terminées de la session.
- La barre de progression d’un téléchargement musical affiche désormais l’avancement de la piste en cours : le pourcentage était calculé par le gestionnaire mais jamais affiché, si bien que la barre restait à zéro pendant toute la durée d’une longue piste.
- Le journal technique est borné à 5 000 lignes : au-delà, les plus anciennes sont supprimées. Un téléchargement de plusieurs heures en mode `--newline` ne ralentit plus l’interface au fil de la session.
- Le minuteur de rafraîchissement des captures s’éteint quand plus aucune capture n’est active, au lieu de réveiller la boucle GTK chaque seconde pendant toute la session.
- Les deux pages de suivi partagent désormais le même composant de liste (`kagestream/ui/job_rows.py`), au lieu de dupliquer la construction et le rafraîchissement des sections.
- **Les managers de capture et de téléchargement ne dépendent plus de la fenêtre GTK.** Ils reçoivent un contexte d’outils (`SourceTools`, `DownloadTools`) et un callback de journal ; les chemins sont relus à chaque usage après une installation de dépendance. La détection des sources (Streamlink, FFprobe, FFmpeg direct) vit désormais dans `media/sources.py`, partagée par l’interface et les managers au lieu d’être dupliquée. Conséquence directe : ces composants sont désormais testables sans interface.
- **Build assaini** : `appimagetool` n’est plus téléchargé puis exécuté sans contrôle — le script utilise celui de la distribution s’il existe, sinon exige une empreinte SHA-256 (`KAGESTREAM_APPIMAGETOOL_SHA256`) et refuse de continuer. L’`AppRun` obsolète qui référençait encore `GUIStream` et un `package-lock.json` vide sans `package.json` sont supprimés du dépôt. Les dépendances sont épinglées (`streamlink>=7,<9`) et PyInstaller est déplacé dans `requirements-build.txt`, séparé des dépendances d’exécution.
- **Refonte de l’interface** : le titre, le statut et les deux horloges passent dans une vraie barre de titre (`Gtk.HeaderBar`), ce qui rend deux lignes d’en-tête permanentes à la zone de contenu. La barre latérale reçoit des icônes, des libellés ellipsés, une section **Outils** lisible et des pastilles de compteurs (captures actives, téléchargements en cours, alerte de santé). La barre d’action globale hors du `Gtk.Stack` disparaît : chaque page porte ses propres actions — durée, taille et santé ne s’affichent plus sur la page YouTube que pendant un téléchargement.
- **Style unifié** : une feuille CSS unique (`ui/theme.py`) fixe l’échelle d’espacement, les titres de page et les cartes de section ; les couleurs sont dérivées du thème GTK, donc le mode sombre est suivi automatiquement. Les trois `Gtk.Frame` hétérogènes et les grilles nues des pages YouTube et Musique deviennent des cartes identiques (`ui/widgets.py`). Les pages Outils défilent et le double défilement de la page Musique est supprimé.
- **Accessibilité et clavier** : mnémoniques sur tous les champs de formulaire, validation par Entrée dans les champs d’URL et d’horaires, infobulles sur les actions, raccourcis `Ctrl+1` à `Ctrl+6` pour les six sections, et état vide explicite dans chaque section des pages Captures et Téléchargements.

### Corrigé

- **Installation des outils sous Windows** : `download_ffmpeg_binaries` et `download_streamlink_appimage` refusaient tout ce qui n’était pas Linux, si bien qu’un utilisateur Windows ne pouvait installer ni FFmpeg ni Streamlink — et donc télécharger aucune vidéo YouTube, qui exige FFmpeg pour réunir vidéo et audio. FFmpeg s’installe désormais depuis les builds BtbN (archive `.zip` x64/ARM64, SHA-256 vérifiée) et Streamlink depuis son build portable officiel (`streamlink/windows-builds`, empreinte publiée, extraction protégée contre les chemins traversants). yt-dlp et Deno géraient déjà Windows.

- **Streamlink Windows dans la release** : il est récupéré depuis les builds portables officiels (`streamlink/windows-builds`), avec vérification de l’empreinte SHA-256 publiée. L’installer via pip échouait sur la compilation de `cffi`, `lxml` et `pycryptodome`, faute de wheels pour le Python MSYS2 et de compilateur sur le runner.

- **Empaquetage Linux honnête** : le script copiait dans l’AppImage le `ffmpeg` du poste de build (lié dynamiquement à ses `libav*`) et un `streamlink` qui n’était qu’un script à shebang local. Ces fichiers étaient cassés ailleurs — et, placés en tête du `PATH` par `AppRun`, masquaient ceux du système. Seuls les outils autonomes sont désormais embarqués ; les autres sont installés par KageStream depuis **Outils**, avec vérification.

- **La vérification de fermeture du fichier TS après un Stop est désormais réelle** : elle se contentait auparavant de tester l’existence du fichier, ce qui renvoyait toujours « fermé » et affichait un message trompeur. Sous Linux, les descripteurs de `/proc` sont inspectés pour savoir si un processus garde encore le fichier ouvert ; ailleurs, la stabilité de la taille et de la date de modification fait foi. Le message affiché distingue maintenant une fermeture confirmée d’un fichier encore détenu.
- **Plus de fausses alertes « flux instable »** : les motifs de surveillance incluaient les mots isolés `segment`, `retry`, `error`, `pts` et `dts`, présents dans la sortie normale d’un flux sain (« Segment 12/40 », « Retrying in 15 seconds », « Non-monotonous DTS »). Ils sont remplacés par des motifs réellement anormaux (`HTTP Error 4xx/5xx`, `connection reset`, `error while decoding`, `packet corrupt`…). Le compteur d’alertes repart de zéro après une reconnexion réussie, au lieu de condamner la nouvelle session avec les alertes de la précédente.
- **Le fichier `kagestream/app.py` est découpé** : il passe de 2 896 à 388 lignes. Les pages (`ui/page_capture.py`, `ui/page_youtube.py`, `ui/page_tools.py`, `ui/page_playlists.py`) et la logique (`ui/logic_links.py`, `ui/logic_youtube.py`, `ui/logic_capture.py`, `ui/logic_dependencies.py`) vivent dans des mixins dédiés ; la fenêtre ne garde que l’assemblage, les états partagés et les horloges. La construction de la commande yt-dlp devient une fonction pure (`media/ytdlp_command.py`), testable sans GTK.
- **Workflows GitHub Actions réparés** : côté Windows, un seul nom de paquet était faux et faisait échouer `pacman` — PyInstaller s’installe sous le nom `mingw-w64-x86_64-pyinstaller`, pas `python-pyinstaller`. Le script de build a en plus un chemin CI dédié : ni `pacman`, ni venv, ni `pip`, puisque MSYS2 fournit déjà tout ; Streamlink est cherché dans le venv puis dans le `PATH`. Le `.bat` est repassé en fins de ligne CRLF (via `.gitattributes`) — `cmd.exe` interprète mal les labels et `goto` d’un batch en LF — et un prérequis manquant renvoie désormais un code d’échec au lieu d’un succès silencieux. Enfin, l’appel `cmd.exe /D /C` depuis le shell MSYS2 est protégé de la conversion automatique des arguments en chemins (`MSYS2_ARG_CONV_EXCL`), qui empêchait `cmd` de recevoir ses options et faisait « réussir » l’étape sans rien construire. Côté Linux, les tests construisent une vraie fenêtre GTK : ils s’exécutent maintenant sous `xvfb-run`. Les trois workflows (Windows, Linux, macOS) sont verts sur le commit `336c5a6`. Ajout d’un workflow **macOS** qui vérifie la portabilité et les tests sans interface (macOS n’est pas une plateforme empaquetée). Les tests d’interface s’ignorent proprement quand aucun serveur d’affichage n’est disponible, au lieu de faire tomber le processus.

- **Boutons sans effet (cause racine de l’application inutilisable)** : le helper de bouton appelait chaque action sans argument, alors que les gestionnaires de la fenêtre attendent le bouton (`test_link(self, button)`, `show_diagnostic(self, button)`, `start_recording(self, button)`…). Chaque clic levait donc un `TypeError` invisible — boutons inertes, dialogues des listes locales et des dépendances impossibles à ouvrir. Le helper détecte désormais la signature de l’action et transmet le bouton quand elle l’attend, ou rien sinon ; les deux formes coexistent dans les pages.
- **Infobulles retirées des champs de formulaire** : un bug GTK 3 connu (gtk#1785) empêche un `GtkComboBox` d’ouvrir son menu lorsqu’une infobulle est affichée au même instant. Seuls les boutons en conservent, l’aide restant dans les textes sous les formulaires.
- **Exécutable reconstruit sans UPX** : la compression UPX du `.spec` est désactivée — elle peut altérer le chargement des bibliothèques GTK et n’apporte rien ici. `build-linux.sh` produit désormais l’exécutable même si `appimagetool` n’est pas vérifiable (il s’arrête après la partie exécutable, avec un message clair, au lieu d’échouer).

- **La file de finalisation ne peut plus se bloquer pour toujours** : l’analyse du TS, le remux, la conversion et la découpe lancent désormais FFmpeg avec un délai garde-fou dimensionné sur la taille du fichier (par exemple 3 min + 1 min/Gio pour un remux, bien plus large pour un réencodage). Au-delà, le groupe de processus est arrêté de force et la capture passe en erreur en conservant le TS — au lieu de rester indéfiniment « En attente de remux » et de bloquer les finalisations suivantes.
- **Fermer KageStream arrête vraiment tout** : enregistrements, téléchargements musicaux et finalisations tournent dans des groupes de processus dédiés ; ils survivaient auparavant à la fermeture de la fenêtre et continuaient d’écrire leurs fichiers en arrière-plan. Le `destroy` de la fenêtre déclenche maintenant un arrêt groupé (SIGINT, puis SIGTERM, puis SIGKILL, en parallèle sur tous les processus).
- Les FFmpeg de finalisation sont lancés dans leur propre groupe de session (comme l’enregistrement), ce qui rend le bouton Stop efficace pendant un remux ou une conversion — sous Linux comme sous Windows.
- **Analyse musicale : le bouton Analyser pouvait rester désactivé à vie**. Une exception imprévue pendant l’analyse (par exemple un numéro de piste inattendu renvoyé par yt-dlp) tuait le thread en silence. L’erreur est maintenant affichée dans la barre d’état et le bouton est toujours réactivé.
- **Annulation d’une programmation ignorée dans la dernière seconde** : si l’annulation était demandée pendant l’ultime attente avant l’heure de départ, l’enregistrement démarrait quand même. Le drapeau d’annulation est désormais revérifié juste avant le lancement.
- **Annuler un téléchargement musical figeait l’interface** jusqu’à 11 secondes le temps d’arrêter yt-dlp (SIGINT, puis SIGTERM, puis SIGKILL). L’arrêt s’exécute maintenant dans un thread d’arrière-plan, comme pour les captures.
- La fenêtre de découpe d’un enregistrement est désormais modale (plus de fenêtres empilées par double-clic) et la durée totale est mesurée par FFprobe en arrière-plan : plus de gel de l’interface à l’ouverture sur les gros fichiers.
- Le refus YouTube « Sign in to confirm you’re not a bot » affiche désormais une demande de vérification de session avec les étapes à suivre, plutôt que « Lien non reconnu ». L’erreur détaillée reste dans le journal.

- Certaines sources IPTV/HLS/DASH refusaient la connexion (403) à cause du user-agent par défaut de FFmpeg (`Lavf/x.y`) ou de Streamlink. Le test de lien et l’enregistrement (capture initiale et reprises après reconnexion) envoient désormais un user-agent `curl/8.22.0` et un en-tête `Accept: */*`, aussi bien pour le flux direct FFmpeg que pour Streamlink (Twitch excepté, dont le user-agent par défaut reste nécessaire à la récupération des jetons d’accès).
- **Stop qui n’arrêtait pas vraiment l’enregistrement** : pour un flux DASH avec vidéo et audio séparés, Streamlink démarre en interne un muxeur FFmpeg (deux tuyaux nommés fusionnés en un seul fichier). Le Stop n’envoyait le signal qu’au process Streamlink de tête ; son muxeur FFmpeg, non signalé, continuait de tourner et d’écrire le fichier indéfiniment après un Stop confirmé dans les logs (`ps aux` le montrait toujours actif). Les captures, les téléchargements YouTube/Dailymotion et les téléchargements musicaux démarrent désormais leur process dans un groupe dédié (`start_new_session`), et l’arrêt (SIGINT/SIGTERM/SIGKILL) cible tout le groupe plutôt qu’un seul PID.

## [0.7.0] - 2026-08-12

### Ajouté

#### Téléchargement de musique

- Nouvelle page **Musique** permettant de coller un lien **YouTube Music**, **SoundCloud** ou **Bandcamp** : le fournisseur est détecté automatiquement à partir du nom d’hôte, puis l’analyse (morceau, album ou playlist) est déléguée à yt-dlp, sans dépendre d’une API officielle.
- Après analyse, affichage du titre, de l’artiste, de l’année, de la pochette et de la liste complète des pistes, avec sélection individuelle et boutons **Tout cocher** / **Tout décocher**.
- Trois profils de téléchargement prêts à l’emploi — **Compatible** (MP3 192 kbps), **Qualité maximale** et **Archivage** (FLAC) — ainsi qu’un profil **Personnalisé** avec choix du format parmi Original, MP3, AAC, M4A, Opus, Vorbis et FLAC.
- Organisation automatique des fichiers téléchargés sous `Artiste/Album`, avec nettoyage des noms de fichiers et protection contre les chemins traversants (path traversal).
- Nouvelle page **Téléchargements** listant les tâches musicales en cours, en attente et terminées, avec barre de progression par piste, annulation et ouverture directe du dossier final.

#### Interface

- Nouvelle barre latérale de navigation (**Capturer**, **Musique**, **YouTube**, **Téléchargements**, **Outils → Dépendances/Diagnostic/Logs**) qui remplace l’ancienne interface à onglets, pour une organisation plus lisible des fonctions déjà présentes et des nouvelles.

### Modifié

- `kagestream.py` devient un lanceur minimal qui importe le nouveau package `kagestream/` ; la gestion des dépendances, l’analyse yt-dlp, l’arrêt robuste des processus, la lecture des listes M3U/XSPF et les utilitaires de chemins/noms de fichiers sont désormais des modules partagés entre la capture existante et le nouveau téléchargement musical, au lieu de vivre uniquement dans l’ancien script unique.
- `build-linux.sh` vérifie désormais la présence du package `kagestream/` et de la nouvelle interface à barre latérale avant de construire l’AppImage, à la place de l’ancienne vérification liée aux onglets.

## [0.6.1] - 2026-07-31

### Ajouté

- Programmation d’un enregistrement directement depuis la fenêtre **Listes locales** : en sélectionnant une chaîne, un nouveau bouton **Programmer** applique l’heure de début/fin saisie sur place, en réutilisant le même mécanisme que le bouton **Programmer** de l’onglet Flux & IPTV. Le bouton **Enregistrer la sélection** est renommé **Enregistrer maintenant** pour plus de clarté à côté de ce nouveau choix.

### Modifié

- Arrêt nettement plus réactif : la vérification de fermeture du fichier TS ajoutait un délai fixe d’au moins 1,2 seconde après chaque arrêt alors que le processus était déjà confirmé terminé ; elle ne fait plus qu’une vérification immédiate. Les paliers d’escalade SIGINT/SIGTERM/SIGKILL sont aussi raccourcis (3 s + 3 s + 5 s au lieu de 6 s + 6 s + 10 s), sans rien perdre de la garantie d’arrêt forcé.
- Après un Stop destiné à un remux MKV/MP4, l’analyse complète du fichier ne se lance plus automatiquement avant même l’affichage du choix « Vérifier le TS / Remuxer directement » : elle ne tourne désormais que si l’utilisateur choisit explicitement de vérifier. Le statut affiche aussi immédiatement « finalisation en cours » dès l’arrêt du processus, pour éviter l’impression que l’application ne répond plus.

## [0.6.0] - 2026-07-30

### Ajouté

#### Enregistrement et arrêt

- Arrêt robuste en trois paliers (SIGINT puis SIGTERM puis SIGKILL) avec attente de la fermeture réelle du processus avant de continuer.
- Vérification de la fermeture effective du fichier TS après l’arrêt, par contrôle de la stabilité de sa taille.
- Reconnexion automatique lorsqu’un flux Streamlink ou FFmpeg direct s’interrompt brutalement : nouvelle tentative toutes les 15 secondes pendant 2 minutes avant d’abandonner et de finaliser l’enregistrement avec les données déjà capturées.
- Fusion automatique des segments récupérés après une ou plusieurs reconnexions, avant l’analyse et le remux.
- Programmation d’un enregistrement avec heure de début et heure de fin, pour Streamlink, l’IPTV et FFmpeg direct. L’arrêt à l’heure de fin suit exactement la même procédure robuste que le bouton **Stop**.

#### Remux et vérification

- Boîte de dialogue proposant, à la fin d’un enregistrement, de vérifier le fichier TS (paquets corrompus, erreurs DTS, timestamps invalides, résumé de l’état général) avant le remux, ou de remuxer directement.
- Remux organisé en paliers de repli successifs : vidéo + audio + sous-titres, puis vidéo + audio seuls si le télétexte ou les sous-titres DVB du multiplex sont incompatibles avec le conteneur, puis un mapping minimal en dernier recours. Le remux tente désormais toujours de produire un fichier plutôt que d’abandonner silencieusement.
- Filtre `aac_adtstoasc` appliqué pendant le remux pour corriger les flux audio AAC de diffusion DVB dépourvus d’un en-tête ADTS exploitable par le conteneur de sortie.

#### Interface

- Affichage de l’heure locale et de l’heure de Tokyo dans la fenêtre principale, actualisées chaque seconde via `zoneinfo`.

### Modifié

- Le bouton **Stop** et l’arrêt automatique programmé partagent désormais la même procédure d’arrêt robuste et la même vérification de fermeture du fichier.
- Le remux ne s’arrête plus après un seul échec sans avoir produit de fichier : il retente automatiquement avec un mapping réduit avant d’abandonner et de proposer le repli MKV ou de conserver le TS.

## [0.5.1] - 2024-07-16

### Ajouté

#### Téléchargement et enregistrement

- Détection automatique des liens YouTube, des sources Streamlink et des flux directement lisibles par FFmpeg.
- Prise en charge directe des sources MPEG-TS, HLS et autres médias reconnus par FFmpeg, sans imposer Streamlink.
- Enregistrement en TS et remux sans réencodage vers MKV ou MP4.
- Reconnexion automatique de FFmpeg pour les flux HTTP et HTTPS interrompus.
- Conservation des données déjà enregistrées lorsqu’un flux s’arrête ou lorsque l’utilisateur appuie sur Stop.
- Affichage en temps réel de la durée, de la taille enregistrée ou de la progression YouTube.

#### YouTube

- Téléchargement des vidéos YouTube avec yt-dlp.
- Sélection automatique de la meilleure vidéo et du meilleur audio disponibles, au-delà de 360p.
- Limite de résolution configurable de 360p à 4320p, ou meilleure qualité sans limite.
- Choix du conteneur final MKV ou MP4.
- Enregistrement des lives YouTube à partir du moment présent.
- Mode expérimental d’enregistrement d’un live depuis son début avec `--live-from-start`.
- Analyse préalable du titre, de la chaîne, de l’état du live, des formats, de la résolution maximale, des tags et des sous-titres.
- Sélection des sous-titres disponibles après analyse du lien.
- Prise en charge des sous-titres automatiques, de leur intégration dans la vidéo et de l’exclusion du chat en direct.
- Intégration facultative des métadonnées, des tags et de la miniature.
- Conservation facultative du fichier `.info.json` complet.
- Détection de Deno, Node.js, QuickJS ou Bun pour éviter les formats YouTube limités.
- Blocage explicite du téléchargement YouTube lorsqu’aucun moteur JavaScript n’est disponible, afin d’éviter une vidéo limitée à 360p.
- Arrêt propre de yt-dlp avec finalisation du fichier déjà téléchargé lorsque cela est possible.

#### Listes locales

- Détection automatique des fichiers `.m3u`, `.m3u8` et `.xspf` placés à côté de l’AppImage ou du script.
- Lecture des titres, groupes, albums, créateurs, URL distantes et chemins locaux présents dans les listes.
- Résolution des chemins relatifs depuis le dossier de la liste.
- Suppression des liens dupliqués au chargement.
- Nouvelle fenêtre affichant toutes les sources disponibles.
- Filtrage par fichier, recherche par nom, groupe ou URL et actualisation des listes sans redémarrer KageStream.
- Lancement de l’enregistrement de la source sélectionnée en TS, MKV ou MP4.

#### Dépendances

- Recherche prioritaire des outils dans le dossier utilisateur de KageStream, puis dans le dossier `bin` de l’application et enfin dans le `PATH`.
- Gestionnaire de dépendances accessible depuis la fenêtre **Mises à jour**.
- Bouton d’installation de tous les éléments manquants.
- Installation ou mise à jour individuelle de yt-dlp, Deno, FFmpeg/FFprobe et Streamlink.
- Téléchargement du binaire autonome officiel yt-dlp adapté à l’architecture.
- Téléchargement du binaire officiel Deno adapté à la plateforme.
- Installation de l’AppImage officielle Streamlink sous Linux x86_64 et ARM64.
- Installation de FFmpeg et FFprobe depuis les builds Linux BtbN référencés par le site FFmpeg.
- Vérification SHA-256 obligatoire avant activation de chaque téléchargement.
- Installation atomique dans le dossier utilisateur, sans `sudo`, `pacman` ni modification du système.
- Suppression automatique des téléchargements partiels ou non vérifiés.

#### Diagnostic et robustesse

- Diagnostic détaillé de GTK, Python, Streamlink, yt-dlp, FFmpeg, FFprobe et du moteur JavaScript YouTube.
- Vérification en ligne des versions de Streamlink et yt-dlp.
- Analyse des avertissements produits pendant l’enregistrement.
- Indicateur de santé du stream : non analysé, à surveiller, instable, problème détecté ou OK.
- Analyse du fichier final par FFmpeg afin de détecter les erreurs de paquets, codecs ou horodatages.
- Journalisation des commandes exécutées et des chemins utilisés.
- Proposition automatique d’un repli MKV lorsque le remux MP4 échoue.
- Ouverture directe du dossier contenant le fichier final.

### Modifié

- Le bouton principal indique maintenant **Télécharger / enregistrer** afin de couvrir les vidéos, les lives et les flux classiques.
- Le mode automatique choisit yt-dlp pour YouTube, Streamlink pour les sites compatibles et FFmpeg pour les sources directes.
- Les noms de fichiers sont nettoyés avant leur utilisation et restent limités à une longueur raisonnable.
- Les dépendances installées par KageStream sont conservées hors du montage en lecture seule de l’AppImage.

## [0.5.0]

### Ajouté

- Génération automatique du nom du fichier à partir du titre détecté.

## [0.4.0]

### Ajouté

- Test des liens avant l’enregistrement.

## [0.3.0]

### Ajouté

- Remux des enregistrements.

## [0.2.0]

### Ajouté

- Fenêtre de diagnostic.

## [0.1.0]

### Ajouté

- Première interface GTK de KageStream.
