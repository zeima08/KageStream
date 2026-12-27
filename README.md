# KageStream

KageStream est une application conçue par Zeima pour télécharger des vidéos, enregistrer des lives, sauvegarder des flux réseau et télécharger de la musique sans devoir composer manuellement les commandes Streamlink, yt-dlp ou FFmpeg.

> **Version Rust + Qt.** La migration est fonctionnellement complète et une
> version Rust + Qt est produite pour Linux, Windows et macOS. Elle vérifie les
> dépendances au démarrage, installe aria2 sur Linux, Windows et macOS, teste
> automatiquement les sources et ajoute un profil d’en-têtes de secours. Ce
> README décrit encore principalement la version historique Python/GTK, conservée
> en parallèle. Voir [RUST_QT.md](RUST_QT.md) pour lancer, construire et suivre
> la version Rust + Qt.

L’application accepte les liens YouTube, les sites reconnus par Streamlink, les sources MPEG-TS/HLS directement lisibles par FFmpeg, les liens provenant de listes locales M3U, M3U8 et XSPF, ainsi que les liens YouTube Music, SoundCloud et Bandcamp.

L’interface est organisée autour d’une barre latérale (**Capturer**, **Captures**, **Musique**, **YouTube**, **Téléchargements**, **Outils**) qui regroupe les fonctions par usage. La barre de titre affiche le statut et les deux horloges ; chaque page porte ses propres actions en bas, et des pastilles signalent les captures ou téléchargements en cours.

## Fonctionnalités principales

- Détection automatique du moteur approprié : yt-dlp, Streamlink ou FFmpeg.
- Captures multiples en parallèle : chaque clic sur **Enregistrer** ou **Programmer** ajoute une nouvelle capture sans arrêter les autres — pratique pour plusieurs chaînes TV en même temps. Toutes sont suivies dans la page **Captures**, avec arrêt individuel. La finalisation (vérification, remux, conversion) reste séquentielle pour ne pas saturer le CPU si plusieurs captures se terminent en même temps.
- Découpe rapide d’un enregistrement terminé (bornes début/fin, copie de flux sans réencodage) pour obtenir un seul fichier propre à partager.
- Téléchargement de musique depuis YouTube Music, SoundCloud et Bandcamp, avec sélection des pistes, profils de format (Compatible, Qualité maximale, Archivage, Personnalisé) et file de téléchargement dédiée.
- Téléchargement YouTube dans la meilleure qualité vidéo et audio disponibles.
- Limite de résolution configurable jusqu’à 8K.
- Enregistrement des lives YouTube à partir de maintenant ou, de façon expérimentale, depuis leur début.
- Choix et intégration des sous-titres manuels ou automatiques.
- Intégration des métadonnées, tags, miniatures et fichiers `.info.json`.
- Enregistrement des flux classiques en TS, MKV ou MP4.
- Arrêt robuste des enregistrements (SIGINT puis SIGTERM puis SIGKILL) avec vérification que le fichier TS est bien fermé.
- Reconnexion automatique en cas de coupure momentanée d’un flux Streamlink ou FFmpeg direct, pendant 2 minutes avant abandon.
- Programmation d’un enregistrement avec heure de début et de fin, pour Streamlink, l’IPTV et FFmpeg direct.
- Vérification optionnelle du fichier TS (paquets corrompus, erreurs DTS, timestamps invalides) avant le remux.
- Détection et exploration des listes M3U, M3U8 et XSPF placées à côté de l’application.
- Recherche des chaînes et groupes contenus dans les listes locales.
- Diagnostic des dépendances et analyse de la santé du fichier enregistré.
- Installation directe des dépendances utilisateur sans `sudo` ni gestionnaire de paquets (hors aria2 sous Linux dans la version Rust + Qt).
- Horloge locale et horloge de Tokyo affichées dans la barre de titre de la fenêtre.

## Démarrage

### Depuis une version publiée

Les versions publiées se téléchargent depuis la page [**Releases**](https://github.com/zeima08/KageStream/releases) du dépôt, sans compte ni compilation :

- `KageStream-v0.11.0-x86_64.AppImage` pour Linux (Python/GTK historique) ;
- `KageStream-v0.11.0-Windows-x86_64.zip` pour Windows (l’exécutable et Streamlink) ;
- `KageStream-v0.11.0-macOS-arm64.dmg` pour macOS, ajouté automatiquement après la publication de la release via le workflow **Build macOS DMG** (Apple Silicon, expérimental, voir plus bas) ;
- `KageStream-Rust-Qt-0.11.0-x86_64.AppImage` pour Linux (version Rust + Qt) ;
- `KageStream-Rust-Qt-0.11.0-x86_64-portable.tar.gz` pour Linux sans FUSE (version Rust + Qt) ;
- `KageStream-Rust-Qt-0.11.0-Windows-x86_64.zip` pour Windows (version Rust + Qt) ;
- `KageStream-Rust-Qt-0.11.0-macOS-arm64.dmg` pour macOS (version Rust + Qt, ajouté automatiquement après la publication) ;
- `SHA256SUMS` avec les sommes de tous les fichiers, à vérifier avant usage :

```bash
sha256sum -c SHA256SUMS
```

L’AppImage n’embarque ni FFmpeg ni Streamlink : KageStream les installe lui-même, avec vérification SHA-256, depuis **Outils → Dépendances** au premier lancement. Une compilation locale de l’AppImage ne peut embarquer ces outils que s’ils sont autonomes sur la machine de build — un binaire lié aux bibliothèques du système serait cassé ailleurs.

### Sous macOS (expérimental)

La release publie deux paquets macOS pour **Apple Silicon (arm64)** :

- `KageStream-Rust-Qt-0.11.0-macOS-arm64.dmg` : version Rust + Qt, macOS 14.4+,
  runtime Qt/QML embarqué ;
- `KageStream-v0.11.0-macOS-arm64.dmg` : version Python/GTK historique,
  macOS 15+.

Le workflow **Build macOS DMG** se déclenche automatiquement après la release
pour construire les deux DMG, les ajouter et recalculer `SHA256SUMS`. Si GitHub
ne fournit pas de runner macOS, relance-le plus tard depuis
**Actions → Build macOS DMG → Run workflow** avec le `release_tag` (par exemple
`v0.11.0`) : la release Linux/Windows/Rust/Qt n’est pas bloquée pour autant.
Ces paquets ne sont pas signés avec un compte développeur Apple ni notarisés ;
la CI prouve seulement qu’ils démarrent sur un runner GitHub, pas qu’ils se
comportent correctement partout. Pas de version Intel ni de macOS antérieur à
14.4.

Outils externes sous macOS :

- **FFmpeg et FFprobe** : KageStream télécharge une version figée (9.1) des builds
  statiques arm64 de [Martin Riedl](https://ffmpeg.martin-riedl.de/), signés par
  leur auteur, et vérifie leur somme SHA-256 avant de les activer. L’assistant
  de l’application Rust/Qt les propose au démarrage ; la version Python/GTK les
  installe depuis **Outils → Dépendances**.
- **Streamlink** : embarqué dans la version Python/GTK ; la version Rust/Qt
  l’installe via Homebrew depuis son assistant de démarrage.
- **yt-dlp, Deno et aria2c** : installés par l’assistant de la version Rust/Qt
  (aria2 via Homebrew).
- Les outils installés avec Homebrew (`/opt/homebrew/bin`, `/usr/local/bin`) sont aussi détectés, même quand l'app est lancée depuis le Finder.

L'application n'est ni signée avec un compte développeur Apple ni notarisée (signature « ad hoc » uniquement) : macOS la bloque au premier lancement. Sous Sequoia, le clic droit → **Ouvrir** ne contourne plus ce blocage. Après avoir copié `KageStream.app` dans Applications :

1. Essaie de l'ouvrir une fois (macOS refuse).
2. Ouvre **Réglages Système → Confidentialité et sécurité**, descends jusqu'au message sur KageStream et clique sur **Ouvrir quand même**.

Ou, depuis un terminal, retire l'attribut de quarantaine :

```bash
xattr -dr com.apple.quarantine /Applications/KageStream.app
```

Pour construire le `.dmg` toi-même (Homebrew : `gtk+3`, `pygobject3`, `gobject-introspection`, `adwaita-icon-theme`) : `./scripts/build-macos.sh`. Le résultat est `dist/KageStream-macOS-arm64.dmg`.

### Avec une AppImage

Rends l’AppImage exécutable puis lance-la :

```bash
chmod +x KageStream-x86_64.AppImage
./KageStream-x86_64.AppImage
```

Une AppImage étant montée en lecture seule, les dépendances téléchargées par KageStream (FFmpeg, Streamlink, yt-dlp, Deno) sont conservées dans un dossier utilisateur persistant :

```text
~/.local/share/KageStream/bin
```

### Avec le script Python

Le lancement du script nécessite Python 3, PyGObject et GTK 3. Les autres outils peuvent ensuite être récupérés depuis la fenêtre **Mises à jour**.

```bash
chmod +x kagestream.py
python3 kagestream.py
```

### Sous Windows

Il n’existe pas de paquet PyGObject officiel sur PyPI : sous Windows, KageStream doit tourner avec le Python fourni par [MSYS2](https://www.msys2.org/) (environnement UCRT64), pas avec le Python de python.org.

1. Installe MSYS2, puis ouvre le terminal **MSYS2 UCRT64** (pas « MSYS2 MSYS »).
2. `pacman -Syu` (relance le terminal si demandé, puis refais `pacman -Syu`).
3. `pacman -S --needed mingw-w64-ucrt-x86_64-python mingw-w64-ucrt-x86_64-python-pip mingw-w64-ucrt-x86_64-python-gobject mingw-w64-ucrt-x86_64-python-tzdata mingw-w64-ucrt-x86_64-gtk3`
4. Depuis ce même terminal, dans le dossier du projet : `./build-windows.bat`

Le script crée un environnement virtuel (`--system-site-packages` pour hériter de GTK/PyGObject de MSYS2), installe les dépendances Python, construit `dist\KageStream.exe` avec PyInstaller, embarque Streamlink à côté de l’exécutable (aucun installateur direct n’existe pour Streamlink sous Windows, contrairement à Linux), puis **lance directement l’exécutable généré**. FFmpeg, yt-dlp et Deno restent à récupérer depuis **Outils → Dépendances et mises à jour** au premier lancement, comme sur les autres plateformes.

Ce chemin de build est plus récent et moins éprouvé que l’AppImage Linux — si la fenêtre ne s’ouvre pas ou plante immédiatement, relance le script depuis le terminal MSYS2 UCRT64 (pour que les bibliothèques GTK soient sur le `PATH`) et vérifie d’abord que `python kagestream.py` fonctionne sans PyInstaller avant de ré-essayer le build.

## Dépendances

### Nécessaires au démarrage de l’interface

- Python 3
- PyGObject (`gi`)
- GTK 3

GTK et PyGObject doivent être fournis par l’AppImage ou le système. KageStream ne tente pas de remplacer les bibliothèques graphiques du système.

### Outils multimédias

| Outil                         | Utilisation                                      | Installation directe        |
| ----------------------------- | ------------------------------------------------ | --------------------------- |
| yt-dlp                        | Vidéos et lives YouTube                          | Oui                         |
| Deno, Node.js, QuickJS ou Bun | Résolution des formats YouTube modernes          | Deno : oui                  |
| FFmpeg                        | Capture directe, assemblage audio/vidéo et remux | Oui — Linux, Windows x86_64/ARM64 et macOS arm64 |
| FFprobe                       | Analyse des sources et diagnostic                | Oui avec FFmpeg             |
| Streamlink                    | Extraction des flux des sites compatibles        | Oui — Linux (AppImage), Windows (build portable) ; embarqué dans le .app macOS |
| aria2c (optionnel)            | Accélère les téléchargements yt-dlp (multi-connexions) | Rust/Qt : oui — Linux, Windows et macOS ; Python : via le gestionnaire de paquets du système |

aria2c n’a pas de binaire autonome officiel pour Linux. La version Rust + Qt
l’installe via le gestionnaire de paquets de la distribution (avec `pkexec`
sur Linux), Homebrew sur macOS ou l’archive officielle sur Windows. La version
Python historique le détecte dans le `PATH` ; il peut être installé avec
`sudo pacman -S aria2` sous Arch, `sudo apt install aria2` sous Debian/Ubuntu
ou `sudo dnf install aria2` sous Fedora.

Pour installer ce qui manque :

1. Ouvre **Outils → Dépendances**.
2. Clique sur **Ouvrir les mises à jour**, puis sur **Installer tous les éléments manquants**.
3. Vérifie la liste proposée puis confirme.

Des boutons séparés permettent aussi de mettre à jour ou réinstaller yt-dlp, Deno, FFmpeg/FFprobe et Streamlink.

Chaque téléchargement est contrôlé avec une somme SHA-256 publiée par sa source avant d’être activé. Un fichier partiel ou non vérifié n’est pas conservé. KageStream utilise en priorité les outils de son dossier utilisateur, puis ceux embarqués dans l’application, puis ceux disponibles dans le `PATH`.

## Télécharger une vidéo YouTube

1. Colle l’URL de la vidéo.
2. Laisse le mode sur **Automatique** ou choisis **Télécharger une vidéo YouTube**.
3. Clique sur **Tester le lien** pour charger le titre, les résolutions et les langues de sous-titres.
4. Choisis la résolution maximale, le conteneur MKV ou MP4 et les options de métadonnées.
5. Sélectionne le dossier de sortie.
6. Clique sur **Télécharger / enregistrer**.

L’option **Meilleure disponible — sans limite** demande à yt-dlp de sélectionner la meilleure piste vidéo et la meilleure piste audio. FFmpeg est ensuite utilisé pour les réunir dans le conteneur final.

KageStream exige un moteur JavaScript compatible pour les téléchargements YouTube. Sans Deno, Node.js, QuickJS ou Bun, l’opération est bloquée afin d’éviter de retomber silencieusement sur une qualité limitée à 360p.

## Enregistrer un live YouTube

Deux modes sont disponibles :

- **Live YouTube — à partir de maintenant** enregistre à partir du direct actuel.
- **Live YouTube — depuis le début** demande à yt-dlp de reprendre le live depuis son commencement lorsque YouTube le permet. Ce mode reste expérimental.

Le bouton **Stop** envoie un arrêt propre à yt-dlp. KageStream tente ensuite de finaliser et conserver les données déjà téléchargées.

## Enregistrer un flux classique ou MPEG-TS

1. Colle l’URL du flux.
2. Utilise le mode **Automatique** ou **Streamlink / flux direct**.
3. Clique sur **Tester le lien**.
4. Choisis la qualité proposée par Streamlink, ou la qualité `source` pour un média direct.
5. Choisis le format TS, MKV ou MP4.
6. Lance l’enregistrement.

KageStream essaie d’abord Streamlink. Si Streamlink ne reconnaît pas le lien, FFprobe puis FFmpeg vérifient s’il s’agit d’une source multimédia directe. Les flux HTTP et HTTPS bénéficient d’options de reconnexion, ainsi que d’un user-agent `curl/8.22.0` et d’un en-tête `Accept: */*` (via Streamlink ou FFmpeg selon le moteur utilisé, Twitch excepté) : certaines sources IPTV/HLS/DASH refusent le user-agent par défaut et ne répondent qu’à ce genre de client.

Si le flux s’interrompt brutalement en cours d’enregistrement (coupure réseau, source IPTV momentanément indisponible), KageStream retente automatiquement de retrouver la source toutes les 15 secondes pendant 2 minutes avant d’abandonner. Si la source revient, l’enregistrement reprend et les segments récupérés sont fusionnés dans le fichier final ; sinon, l’enregistrement s’arrête et conserve les données déjà capturées.

Chaque clic sur **Enregistrer le flux** démarre une nouvelle capture sans toucher aux autres : plusieurs chaînes peuvent être capturées en même temps, chacune avec son propre statut, sa propre santé et son propre bouton d’arrêt, dans la page **Captures**. Le bouton **Stop** de chaque ligne envoie un `SIGINT`, attend quelques secondes, puis escalade en `SIGTERM` et enfin `SIGKILL` si le processus ne se termine pas de lui-même ; KageStream vérifie ensuite qu’aucun processus ne garde le fichier TS ouvert (par inspection des descripteurs de fichiers sous Linux, par stabilité de la taille ailleurs) avant de continuer.

À la fin d’un enregistrement destiné à MKV ou MP4, la ligne correspondante dans la page **Captures** propose de **vérifier le fichier TS** (paquets corrompus, erreurs DTS, timestamps invalides, résumé de l’état général) avant le remux, ou de **remuxer directement**.

La capture est d’abord conservée en MPEG-TS. Pour MKV ou MP4, FFmpeg effectue ensuite un remux sans réencoder la vidéo, en plusieurs paliers de repli : vidéo + audio + sous-titres, puis vidéo + audio seuls si le télétexte ou les sous-titres DVB du multiplex sont incompatibles avec le conteneur, puis un mapping minimal en dernier recours. Le remux corrige aussi automatiquement les flux audio AAC de diffusion DVB dépourvus d’un en-tête ADTS exploitable. Si MP4 refuse certains codecs malgré ces replis, KageStream propose un passage vers MKV et conserve toujours le TS original en cas d’échec.

Cette étape de finalisation (vérification, remux, conversion) est gourmande en CPU : elle est traitée **une capture à la fois**, même si plusieurs enregistrements se terminent en même temps. Une capture en attente de finalisation apparaît avec le statut « En attente de remux » le temps que son tour arrive — l’enregistrement des autres captures n’est jamais affecté.

## Couper une vidéo

Une fois une capture **Terminée** (visible dans la page **Captures**), le bouton **Couper cette vidéo…** permet de retirer un générique en début, une pub en fin, ou tout autre passage inutile, pour n’envoyer qu’un seul fichier propre.

1. Clique sur **Couper cette vidéo…**.
2. Renseigne le **début** et la **fin** à conserver, au format `HH:MM:SS`, `MM:SS` ou en secondes.
3. Confirme : FFmpeg copie le flux (sans réencodage) entre ces deux bornes dans un nouveau fichier `<nom>_coupe.<extension>`.

Le fichier original n’est jamais modifié ni supprimé — la découpe crée toujours un fichier séparé. KageStream reste un outil de capture, pas un éditeur vidéo complet : seule une plage unique à conserver peut être définie.

## Télécharger de la musique

Dans la barre latérale, ouvre **Musique**.

1. Colle un lien YouTube Music, SoundCloud ou Bandcamp (morceau, album ou playlist).
2. Clique sur **Analyser**. KageStream détecte automatiquement le fournisseur à partir de l’URL puis délègue l’analyse à yt-dlp — aucune API officielle n’est nécessaire.
3. Vérifie le titre, l’artiste, la pochette et la liste des pistes. Décoche celles que tu ne veux pas télécharger, ou utilise **Tout cocher** / **Tout décocher**.
4. Choisis un profil : **Compatible** (MP3 192 kbps), **Qualité maximale**, **Archivage** (FLAC), ou **Personnalisé** pour choisir toi-même le format parmi MP3, AAC, M4A, Opus, Vorbis, FLAC ou l’original sans conversion.
5. Choisis le dossier de destination puis clique sur **Télécharger la sélection**.

Chaque piste est enregistrée sous `Artiste/Album/` dans le dossier choisi, avec des noms de fichiers nettoyés. La progression est visible dans la page **Téléchargements**, qui liste les tâches en cours, en attente et terminées, permet d’annuler une tâche active et d’ouvrir directement le dossier une fois le téléchargement terminé.

## Programmer un enregistrement

Dans la page **Capturer**, la section **Programmation** permet de définir :

- une **heure de début** (format `HH:MM` ou `HH:MM:SS`) ;
- une **heure de fin** dans le même format.

Colle le lien à enregistrer, renseigne les deux heures puis clique sur **Programmer**. KageStream attend automatiquement l’heure de début, lance l’enregistrement, puis l’arrête à l’heure de fin en suivant exactement la même procédure robuste que le bouton **Stop**. La programmation apparaît aussitôt dans la page **Captures**, avec un bouton **Annuler la programmation** sur sa ligne — plusieurs programmations (et captures déjà en cours) peuvent coexister sans s’attendre.

La programmation fonctionne avec Streamlink, l’IPTV et FFmpeg direct. Si l’heure de fin est antérieure à l’heure de début, KageStream programme l’arrêt le lendemain.

## Utiliser des listes M3U et XSPF

Place un ou plusieurs fichiers parmi les formats suivants dans le même dossier que l’AppImage :

```text
*.m3u
*.m3u8
*.xspf
```

Lors de l’exécution du script Python, utilise le dossier contenant le script.

Clique ensuite sur **Listes locales**. La fenêtre permet de :

- choisir une liste ou afficher toutes les listes ;
- rechercher un nom, un groupe ou une URL ;
- actualiser les fichiers sans redémarrer ;
- choisir TS, MKV ou MP4 ;
- lancer l’enregistrement du lien sélectionné.

Les chemins relatifs sont résolus depuis le dossier de leur liste. Les URL et chemins en double sont ignorés.

## Diagnostic et journaux

Le bouton **Diagnostic** affiche l’état et la version de :

- GTK et Python ;
- Streamlink ;
- yt-dlp ;
- FFmpeg et FFprobe ;
- Deno, Node.js, QuickJS ou Bun.

Pendant un enregistrement, KageStream surveille les messages de Streamlink et FFmpeg. Une fois la capture terminée, FFmpeg relit le fichier afin de repérer les paquets corrompus, les erreurs de décodage et les horodatages incohérents.

Les commandes exécutées et les erreurs détaillées restent visibles dans la zone de journal de la fenêtre principale.

## Résolution des problèmes

### YouTube demande « Sign in to confirm you’re not a bot »

Le lien a été reconnu, mais YouTube demande une vérification de session.

1. Ouvre la vidéo dans ton navigateur et effectue la vérification demandée par YouTube.
2. Dans KageStream, ouvre **Outils → Dépendances** et sélectionne ce navigateur sous **Session YouTube**.
3. Relance **Tester le lien** ou **Analyser** pour YouTube Music, puis le téléchargement.

Ce choix autorise yt-dlp à lire les cookies du navigateur pour YouTube et YouTube Music ; il reste actif jusqu’à la fermeture de KageStream. Pour le désactiver, choisis **Sans cookies**. Si le navigateur n’est pas accessible ou si le blocage persiste, consulte le journal technique et mets yt-dlp à jour depuis **Dépendances et mises à jour**. L’accès aux cookies dépend de l’installation du navigateur et de son profil.

Voir la [documentation officielle de yt-dlp sur les cookies](https://github.com/yt-dlp/yt-dlp/wiki/FAQ#how-do-i-pass-cookies-to-yt-dlp).

### YouTube reste limité à 360p

Ouvre **Mises à jour** et installe Deno. Relance ensuite **Tester le lien**. KageStream bloque normalement le téléchargement lorsque le moteur JavaScript manque, précisément pour éviter ce résultat.

### yt-dlp ou un miroir Arch est indisponible

Utilise **Mises à jour → Installer yt-dlp directement**. Le binaire autonome est téléchargé depuis les versions officielles de yt-dlp et ne dépend pas de `pacman`.

### Une liste locale n’apparaît pas

Vérifie que le fichier possède bien l’extension `.m3u`, `.m3u8` ou `.xspf` et qu’il se trouve à côté du fichier AppImage, pas dans son montage temporaire. Clique ensuite sur **Actualiser** dans la fenêtre des listes.

### Le remux MP4 ou MKV échoue

KageStream retente automatiquement avec un mapping réduit (sous-titres puis pistes secondaires exclus) avant d’abandonner : le télétexte, les sous-titres DVB ou un flux audio AAC de diffusion mal formé sont les causes les plus fréquentes d’un multiplex IPTV/DVB incompatible avec un conteneur. Si toutes les tentatives échouent malgré tout, accepte le repli MKV proposé pour un MP4, ou conserve le fichier TS créé pendant la capture — il n’est jamais supprimé. Le détail des tentatives et des erreurs FFmpeg reste visible dans le journal technique.

### Streamlink ou FFmpeg n’est pas détecté

Ouvre **Mises à jour** et utilise le bouton global d’installation. Le chemin réellement détecté est visible dans **Diagnostic**.

### Une source directe (IPTV/HLS) refuse la connexion

KageStream utilise automatiquement le user-agent `curl/8.22.0` et l’en-tête `Accept: */*` pour toute source HTTP/HTTPS (test comme enregistrement), que la source passe par Streamlink (flux DASH/HLS génériques) ou par FFmpeg direct — Twitch excepté, dont le user-agent par défaut de Streamlink reste nécessaire à la récupération des jetons d’accès. Certains fournisseurs IPTV filtrent le user-agent par défaut (`Lavf/x.y` pour FFmpeg, celui de Streamlink pour les flux DASH/HLS) et bloquent la connexion avec une erreur 403. Si une source refuse toujours la connexion malgré ça, le problème vient probablement d’autre chose (jeton d’accès expiré ou lié à une session/IP précise, restriction géographique) — consulte le journal technique pour le code d’erreur HTTP exact.

## Limites connues

- Plusieurs captures (Streamlink/IPTV/FFmpeg direct) peuvent tourner en même temps, mais un seul téléchargement YouTube/Dailymotion ou un seul téléchargement musical peuvent être actifs à la fois.
- La finalisation des captures (vérification, remux, conversion) est traitée une à la fois, même si plusieurs enregistrements se terminent au même moment.
- La découpe d’une vidéo se limite à une seule plage début/fin en copie de flux ; KageStream n’a pas vocation à devenir un éditeur vidéo complet.
- Le mode live YouTube depuis le début dépend des possibilités offertes par YouTube et yt-dlp.
- Les contenus protégés par DRM ne sont pas pris en charge.
- L’installation directe de Streamlink et FFmpeg couvre Linux et Windows x86_64/ARM64. Sous Windows, Streamlink s’installe depuis son build portable officiel (empreinte SHA-256 vérifiée) et FFmpeg depuis les builds BtbN.
- L’AppImage Streamlink nécessite une distribution Linux basée sur glibc.
- Une interruption brutale du système peut laisser un fichier `.part` ou un TS incomplet, même si KageStream essaie de finaliser proprement les arrêts demandés depuis l’interface.
- La reconnexion automatique et la programmation d’un enregistrement fonctionnent avec Streamlink, l’IPTV et FFmpeg direct, mais pas encore avec YouTube.
- La file de téléchargement musical traite une piste à la fois et ne survit pas à un redémarrage de KageStream ; l’organisation des fichiers est fixée à `Artiste/Album` sans option de personnalisation pour l’instant.
- Sur des distributions basée sur Arch,il est possible que les dépendances ne veulent pas se télécharger automatiquement,merci de récupérés les dépendances via le ``` sudo pacman -S``` suivi de la dépendance manquante.
## Historique

Consulte [CHANGELOG.md](CHANGELOG.md) pour le détail des évolutions.

## Utilisation responsable

Télécharge ou enregistre uniquement les contenus que tu as le droit de conserver. Les conditions d’utilisation des plateformes et les lois applicables restent à respecter.

## Licence

KageStream est distribué sous une licence dérivée de BSD 3 clauses avec conditions supplémentaires — texte complet en [anglais (LICENSE)](LICENSE) et en [français (LICENSE.fr)](LICENSE.fr), ce dernier faisant foi en cas de divergence. En résumé :

- Téléchargement, utilisation, modification et redistribution libres, y compris à des fins commerciales.
- Tout fork publié doit conserver la licence et mentionner clairement **Zeima** comme auteur d’origine du projet.
- Il est strictement interdit d’utiliser KageStream, modifié ou non, pour envoyer du spam ou pour toute tentative de piratage, d’intrusion ou de contournement de protections (DRM, authentification, etc.) — une violation entraîne la révocation immédiate de la licence.
- Le logiciel est fourni sans garantie ; voir le fichier LICENSE pour les clauses complètes de non-garantie et de responsabilité.

Ce n’est pas une licence open source au sens strict de l’OSI (elle restreint certains usages), mais une licence « source disponible ».
