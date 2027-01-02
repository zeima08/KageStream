import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Window
import QtMultimedia
import "config.js" as Config

ApplicationWindow {
    id: root
    width: 1240
    height: 880
    visible: true
    title: "KageStream — Rust + Qt"
    color: palette.window

    palette.window: "#0f141b"
    palette.windowText: "#e6edf5"
    palette.base: "#151b24"
    palette.alternateBase: "#1c2430"
    palette.toolTipBase: "#1c2430"
    palette.toolTipText: "#e6edf5"
    palette.text: "#e6edf5"
    palette.button: "#1a212b"
    palette.buttonText: "#e6edf5"
    palette.brightText: "#ffffff"
    palette.light: "#f4f8ff"
    palette.midlight: "#334155"
    palette.mid: "#263243"
    palette.dark: "#080c12"
    palette.shadow: "#000000"
    palette.highlight: "#4f8ef7"
    palette.highlightedText: "#ffffff"
    palette.link: "#7aa7ff"
    palette.linkVisited: "#b794f4"

    property string baseUrl: Config.BASE_URL
    property var jobs: []
    property var youtubeJobs: []
    property var musicJobs: []
    property var tools: ({})
    property string page: "capture"
    property string formError: ""
    property string notice: ""
    property string testResult: ""
    property bool testing: false
    property string youtubeError: ""
    property bool youtubeAnalyzing: false
    property var youtubeAnalysis: null
    property var youtubeSubtitleOptions: root.defaultYoutubeSubtitleOptions()
    property var youtubeAudioTracks: []
    property var selectedYoutubeAudioLanguages: []
    property var captureAudioTracks: []
    property var selectedCaptureAudioKeys: []
    property string musicError: ""
    property var musicAlbum: null
    property var selectedTrackIndexes: []
    property bool analysisBusy: false
    property var playlistEntries: []
    property var playlistFiles: []
    property string playlistDirectory: ""
    property string playlistSearch: ""
    property var playlistSelected: null
    property bool playlistLoading: false
    property string playlistError: ""
    property bool installingYtdlp: false
    property bool installingDeno: false
    property bool installingFfmpeg: false
    property bool installingStreamlink: false
    property bool installingAria2: false
    readonly property bool installingAnyDependency: installingYtdlp || installingDeno || installingFfmpeg || installingStreamlink || installingAria2
    property string depMessage: ""
    property string logText: ""
    property int logSince: 0
    property string clockText: Qt.formatDateTime(new Date(), "hh:mm:ss")
    property string previewJobId: ""
    property string previewJobLabel: ""
    property string previewPath: ""
    property bool testFailed: false
    property int testRequestId: 0
    property bool startupCheckDone: false
    property bool startupInstalling: false
    property string startupCurrentLabel: ""
    property string startupError: ""
    property var startupMissing: []
    property var scheduleSlots: []

    property var activeJobs: jobs.filter(function(job) { return isActiveState(job.state); })
    property var pendingJobs: jobs.filter(function(job) { return job.state === "pending"; })
    property var doneJobs: jobs.filter(function(job) { return isActiveState(job.state) === false && job.state !== "pending"; })
    property var youtubeActiveJobs: youtubeJobs.filter(function(job) { return job.state === "pending" || job.state === "downloading"; })
    property var youtubeDoneJobs: youtubeJobs.filter(function(job) { return job.state === "finished" || job.state === "cancelled" || job.state === "error"; })
    property var musicActiveJobs: musicJobs.filter(function(job) { return job.state === "pending" || job.state === "downloading"; })
    property var musicDoneJobs: musicJobs.filter(function(job) { return job.state === "finished" || job.state === "cancelled" || job.state === "error"; })
    property var filteredPlaylistEntries: playlistEntries.filter(function(entry) {
        var query = playlistSearch.trim().toLowerCase();
        if (!query) {
            return true;
        }
        return (entry.title + " " + entry.group + " " + entry.source + " " + entry.url).toLowerCase().indexOf(query) !== -1;
    })
    property var cookieBrowserOptions: [{"label": "Aucun — détection automatique", "value": ""}].concat((tools.browsers || []).map(function(browser) {
        return {"label": browser, "value": browser};
    }))

    function isActiveState(state) {
        return ["recording", "reconnecting", "waiting_finalize", "decision_remux",
                "verifying", "decision_post_verify", "remuxing", "decision_mkv",
                "converting"].indexOf(state) !== -1;
    }

    function formatDuration(seconds) {
        seconds = Math.max(0, Math.floor(seconds || 0));
        var hours = Math.floor(seconds / 3600);
        var minutes = Math.floor((seconds % 3600) / 60);
        var secs = seconds % 60;
        return (hours < 10 ? "0" : "") + hours + ":" + (minutes < 10 ? "0" : "") + minutes + ":" + (secs < 10 ? "0" : "") + secs;
    }

    function formatTimecode(seconds) {
        var value = Math.max(0, Number(seconds) || 0);
        var hours = Math.floor(value / 3600);
        var minutes = Math.floor((value % 3600) / 60);
        var secs = value % 60;
        var secondsText = secs.toFixed(3);
        if (secs < 10) {
            secondsText = "0" + secondsText;
        }
        return (hours < 10 ? "0" : "") + hours + ":" + (minutes < 10 ? "0" : "") + minutes + ":" + secondsText;
    }

    function toFileUrl(path) {
        if (!path) {
            return "";
        }
        var normalized = path.replace(/\\/g, "/");
        if (normalized.charAt(0) !== "/") {
            normalized = "/" + normalized;
        }
        return "file://" + normalized.split("/").map(function(part) {
            return encodeURIComponent(part);
        }).join("/");
    }

    function assetUrl(name) {
        return baseUrl + "/assets/" + name;
    }

    function request(method, path, payload, callback) {
        var xhr = new XMLHttpRequest();
        xhr.open(method, baseUrl + path);
        if (payload !== null) {
            xhr.setRequestHeader("Content-Type", "application/json");
        }
        xhr.onreadystatechange = function() {
            if (xhr.readyState !== XMLHttpRequest.DONE) {
                return;
            }
            var body = null;
            try {
                body = JSON.parse(xhr.responseText);
            } catch (error) {
                body = null;
            }
            if (callback) {
                callback(xhr.status, body, xhr.responseText);
            }
        };
        xhr.send(payload === null ? null : JSON.stringify(payload));
    }

    function refreshState() {
        request("GET", "/api/state", null, function(status, body) {
            if (status === 200 && body) {
                jobs = body.jobs;
                youtubeJobs = body.youtube_jobs || [];
                musicJobs = body.music_jobs || [];
                tools = body.tools;
                if (!startupCheckDone) {
                    checkStartupDependencies();
                }
            }
        });
    }

    function refreshLogs() {
        request("GET", "/api/logs?since=" + logSince, null, function(status, body) {
            if (status !== 200 || !body) {
                return;
            }
            var entries = body.entries || [];
            if (entries.length > 0) {
                var text = "";
                for (var index = 0; index < entries.length; index++) {
                    text += entries[index].text + "\n";
                }
                logText += text;
                if (logText.length > 700000) {
                    logText = logText.slice(logText.length - 600000);
                }
            }
            logSince = body.next || logSince;
        });
    }

    function postAction(path, payload) {
        request("POST", path, payload || {}, function(status, body) {
            if (status >= 400) {
                notice = (body && body.error) ? body.error : "Action impossible.";
            } else {
                notice = "";
            }
            refreshState();
        });
    }

    function installDependency(kind) {
        depMessage = "";
        if (kind === "ytdlp") {
            installingYtdlp = true;
        } else if (kind === "deno") {
            installingDeno = true;
        } else if (kind === "ffmpeg") {
            installingFfmpeg = true;
        } else if (kind === "streamlink") {
            installingStreamlink = true;
        } else if (kind === "aria2") {
            installingAria2 = true;
        }
        request("POST", "/api/deps/install/" + kind, {}, function(status, body) {
            if (kind === "ytdlp") {
                installingYtdlp = false;
            } else if (kind === "deno") {
                installingDeno = false;
            } else if (kind === "ffmpeg") {
                installingFfmpeg = false;
            } else if (kind === "streamlink") {
                installingStreamlink = false;
            } else if (kind === "aria2") {
                installingAria2 = false;
            }
            if (status === 200 && body) {
                depMessage = "Installé : " + body.path + " — " + body.version;
                refreshState();
            } else {
                depMessage = (body && body.error) ? body.error : "Installation impossible.";
            }
        });
    }

    function missingDependencies() {
        var missing = [];
        if (!tools.ffmpeg || !tools.ffprobe) {
            missing.push({ "kind": "ffmpeg", "label": "FFmpeg + FFprobe" });
        }
        if (!tools.streamlink) {
            missing.push({ "kind": "streamlink", "label": "Streamlink" });
        }
        if (!tools.ytdlp) {
            missing.push({ "kind": "ytdlp", "label": "yt-dlp" });
        }
        if (!tools.javascript_runtime_path) {
            missing.push({ "kind": "deno", "label": "Deno (runtime JavaScript)" });
        }
        if (!tools.aria2c) {
            missing.push({ "kind": "aria2", "label": "aria2c (téléchargements accélérés)" });
        }
        return missing;
    }

    function checkStartupDependencies() {
        if (startupCheckDone) {
            return;
        }
        startupCheckDone = true;
        startupMissing = missingDependencies();
        if (startupMissing.length > 0) {
            startupError = "";
            startupDialog.open();
        }
    }

    function startMissingInstall() {
        if (startupInstalling) {
            return;
        }
        var queue = missingDependencies();
        if (queue.length === 0) {
            startupDialog.close();
            return;
        }
        startupMissing = queue;
        startupError = "";
        startupInstalling = true;
        runMissingInstall(queue);
    }

    function runMissingInstall(queue) {
        if (queue.length === 0) {
            startupInstalling = false;
            startupCurrentLabel = "";
            refreshState();
            startupDialog.close();
            return;
        }
        var item = queue.shift();
        startupCurrentLabel = item.label;
        request("POST", "/api/deps/install/" + item.kind, {}, function(status, body) {
            if (status === 200 && body) {
                startupMissing = startupMissing.filter(function(entry) {
                    return entry.kind !== item.kind;
                });
                runMissingInstall(queue);
            } else {
                startupInstalling = false;
                startupCurrentLabel = "";
                startupError = (body && body.error) ? body.error : "Installation impossible.";
                refreshState();
            }
        });
    }

    function buildCapturePayload() {
        formError = "";
        var url = urlField.text.trim();
        if (!url) {
            formError = "Colle un lien avant de lancer l’enregistrement.";
            return null;
        }
        return {
            "url": url,
            "quality": qualityField.text.trim() || "best",
            "twitch_preference": twitchCombo.currentValue,
            "profile": profileCombo.currentValue,
            "video_bitrate_kbps": bitrateCombo.currentValue || 12000,
            "output_format": formatCombo.currentValue,
            "filename": filenameField.text.trim(),
            "folder": folderField.text.trim(),
            "headers_text": headersArea.text,
            "audio_indexes": root.selectedCaptureAudioIndexes(),
            "audio_languages": root.selectedCaptureAudioLanguages()
        };
    }

    function captureAudioKey(track) {
        if (track.language && track.language.length > 0) {
            return "lang:" + track.language;
        }
        return "index:" + track.index;
    }

    function selectedCaptureAudioIndexes() {
        if (captureAudioTracks.length <= 1 || selectedCaptureAudioKeys.length === 0
                || selectedCaptureAudioKeys.length === captureAudioTracks.length) {
            return [];
        }
        var indexes = [];
        for (var index = 0; index < captureAudioTracks.length; index++) {
            var track = captureAudioTracks[index];
            if (selectedCaptureAudioKeys.indexOf(captureAudioKey(track)) !== -1) {
                indexes.push(track.index);
            }
        }
        return indexes;
    }

    function selectedCaptureAudioLanguages() {
        if (captureAudioTracks.length <= 1 || selectedCaptureAudioKeys.length === 0
                || selectedCaptureAudioKeys.length === captureAudioTracks.length) {
            return [];
        }
        var languages = [];
        for (var index = 0; index < captureAudioTracks.length; index++) {
            var track = captureAudioTracks[index];
            if (selectedCaptureAudioKeys.indexOf(captureAudioKey(track)) !== -1
                    && track.language && track.language.length > 0
                    && languages.indexOf(track.language) === -1) {
                languages.push(track.language);
            }
        }
        return languages;
    }

    function toggleCaptureAudio(key, checked) {
        var updated = selectedCaptureAudioKeys.slice();
        if (checked) {
            if (updated.indexOf(key) === -1) {
                updated.push(key);
            }
        } else {
            updated = updated.filter(function(value) { return value !== key; });
        }
        selectedCaptureAudioKeys = updated;
    }

    function toggleYoutubeAudio(language, checked) {
        var updated = selectedYoutubeAudioLanguages.slice();
        if (checked) {
            if (updated.indexOf(language) === -1) {
                updated.push(language);
            }
        } else {
            updated = updated.filter(function(value) { return value !== language; });
        }
        selectedYoutubeAudioLanguages = updated;
    }

    function startCapture() {
        var payload = buildCapturePayload();
        if (!payload) {
            return;
        }
        if (captureAudioTracks.length > 1 && selectedCaptureAudioKeys.length === 0) {
            formError = "Sélectionne au moins une piste audio.";
            return;
        }
        request("POST", "/api/captures", payload, function(status, body) {
            if (status === 201) {
                urlField.text = "";
                filenameField.text = "";
                root.page = "captures";
                refreshState();
            } else {
                formError = (body && body.error) ? body.error : "Impossible de démarrer la capture.";
            }
        });
    }

    function parseTimeOfDay(text) {
        var match = /^(\d{1,2}):(\d{2})(?::(\d{2}))?$/.exec(text.trim());
        if (!match) {
            return null;
        }
        var hours = parseInt(match[1], 10);
        var minutes = parseInt(match[2], 10);
        var seconds = match[3] ? parseInt(match[3], 10) : 0;
        if (hours > 23 || minutes > 59 || seconds > 59) {
            return null;
        }
        return hours * 3600 + minutes * 60 + seconds;
    }

    function nextOccurrence(secondsOfDay, after) {
        var candidate = new Date(after.getTime());
        candidate.setHours(0, 0, 0, 0);
        candidate.setSeconds(secondsOfDay);
        if (candidate.getTime() <= after.getTime()) {
            candidate.setDate(candidate.getDate() + 1);
        }
        return candidate;
    }

    function currentScheduleSlot() {
        var startSeconds = parseTimeOfDay(scheduleStartField.text);
        var endSeconds = parseTimeOfDay(scheduleEndField.text);
        if (startSeconds === null || endSeconds === null) {
            return null;
        }
        var now = new Date();
        var startAt = nextOccurrence(startSeconds, now);
        var endAt = nextOccurrence(endSeconds, startAt);
        return {
            "start": startAt.getTime() / 1000,
            "end": endAt.getTime() / 1000,
            "label": scheduleStartField.text.trim() + " → " + scheduleEndField.text.trim()
        };
    }

    function addScheduleSlot() {
        formError = "";
        var slot = currentScheduleSlot();
        if (!slot) {
            formError = "Heures invalides. Utilise HH:MM ou HH:MM:SS.";
            return;
        }
        var updated = scheduleSlots.slice();
        for (var index = 0; index < updated.length; index++) {
            if (updated[index].label === slot.label) {
                formError = "Ce créneau est déjà dans la liste.";
                return;
            }
        }
        updated.push(slot);
        scheduleSlots = updated;
    }

    function removeScheduleSlot(index) {
        var updated = scheduleSlots.slice();
        updated.splice(index, 1);
        scheduleSlots = updated;
    }

    function scheduleCapture() {
        var payload = buildCapturePayload();
        if (!payload) {
            return;
        }
        if (captureAudioTracks.length > 1 && selectedCaptureAudioKeys.length === 0) {
            formError = "Sélectionne au moins une piste audio.";
            return;
        }
        var slots = scheduleSlots.slice();
        if (slots.length === 0) {
            var slot = currentScheduleSlot();
            if (!slot) {
                formError = "Heures invalides. Utilise HH:MM ou HH:MM:SS.";
                return;
            }
            slots.push(slot);
        }
        payload.schedule_slots = slots.map(function(item) {
            return { "start": item.start, "end": item.end };
        });
        request("POST", "/api/captures", payload, function(status, body) {
            if (status === 201) {
                urlField.text = "";
                filenameField.text = "";
                scheduleSlots = [];
                root.page = "captures";
                refreshState();
            } else {
                formError = (body && body.error) ? body.error : "Impossible de programmer la capture.";
            }
        });
    }

    function testLink() {
        var payload = buildCapturePayload();
        if (!payload) {
            return;
        }
        var requestId = ++testRequestId;
        testing = true;
        testFailed = false;
        testResult = "Test du lien en cours…";
        request("POST", "/api/test", {
            "url": payload.url,
            "headers_text": payload.headers_text,
            "quality": payload.quality,
            "twitch_preference": payload.twitch_preference
        }, function(status, body) {
            if (requestId !== testRequestId) {
                return;
            }
            testing = false;
            if (status === 200 && body && body.supported) {
                testFailed = false;
                testResult = "Source détectée : " + body.backend
                             + (body.auto_headers ? " (en-têtes automatiques)" : "")
                             + " — " + body.details;
                captureAudioTracks = body.audio_tracks || [];
                selectedCaptureAudioKeys = captureAudioTracks.map(function(track) {
                    return root.captureAudioKey(track);
                });
                if (captureAudioTracks.length > 1) {
                    testResult += " — " + captureAudioTracks.length + " pistes audio";
                }
            } else if (status === 200 && body) {
                testFailed = true;
                captureAudioTracks = [];
                selectedCaptureAudioKeys = [];
                testResult = "Aucune source trouvée — " + body.details;
            } else {
                testFailed = true;
                testResult = (body && body.error) ? body.error : "Test du lien impossible.";
            }
        });
    }

    function autoTestLink() {
        if (urlField.text.trim().length === 0) {
            return;
        }
        testLink();
    }

    function youtubeToolsSummary() {
        var parts = [];
        parts.push(tools.ytdlp ? "yt-dlp : " + (tools.ytdlp_version || "installé") : "yt-dlp : introuvable");
        parts.push(tools.javascript_runtime_name ? "JS : " + tools.javascript_runtime_name : "JS : introuvable");
        parts.push(tools.ffmpeg ? "FFmpeg : installé" : "FFmpeg : introuvable");
        return parts.join("  ·  ");
    }

    function defaultYoutubeSubtitleOptions() {
        return [
            { "label": "Aucun sous-titre", "value": "none", "automatic": false },
            { "label": "Tous les sous-titres — sauf chat", "value": "all", "automatic": false },
            { "label": "Français (fr)", "value": "fr", "automatic": false },
            { "label": "Anglais (en)", "value": "en", "automatic": false }
        ];
    }

    function youtubeAnalysisKind(analysis) {
        if (!analysis) {
            return "Vidéo";
        }
        return analysis.live_status === "is_live" || analysis.live_status === "is_upcoming" ? "Live" : "Vidéo";
    }

    function analyzeYoutube() {
        youtubeError = "";
        var url = youtubeUrlField.text.trim();
        if (!url) {
            youtubeError = "Colle un lien YouTube, Dailymotion ou compatible yt-dlp.";
            return;
        }
        youtubeAnalyzing = true;
        var cookieBrowser = youtubeCookieCombo.currentValue;
        request("POST", "/api/youtube/analyze", {
            "url": url,
            "cookies_browser": cookieBrowser ? cookieBrowser : null
        }, function(status, body) {
            youtubeAnalyzing = false;
            if (status === 200 && body && body.analysis) {
                var analysis = body.analysis;
                youtubeAnalysis = analysis;
                youtubeAudioTracks = analysis.audio_tracks || [];
                selectedYoutubeAudioLanguages = youtubeAudioTracks.map(function(track) {
                    return track.language;
                });
                var options = root.defaultYoutubeSubtitleOptions();
                for (var index = 0; index < analysis.subtitles.length; index++) {
                    var subtitle = analysis.subtitles[index];
                    options.push({
                        "label": subtitle.label,
                        "value": subtitle.code,
                        "automatic": subtitle.automatic
                    });
                }
                var previous = youtubeSubtitlesCombo.currentValue || "none";
                var selected = 0;
                for (var optionIndex = 0; optionIndex < options.length; optionIndex++) {
                    if (options[optionIndex].value === previous) {
                        selected = optionIndex;
                        break;
                    }
                }
                root.youtubeSubtitleOptions = options;
                youtubeSubtitlesCombo.currentIndex = selected;
                if (youtubeFilenameField.text.trim().length === 0 && analysis.title) {
                    youtubeFilenameField.text = root.safeFilename(analysis.title);
                }
            } else {
                youtubeError = (body && body.error) ? body.error : "Analyse impossible.";
            }
        });
    }

    function startYoutubeDownload() {
        youtubeError = "";
        var url = youtubeUrlField.text.trim();
        if (!url) {
            youtubeError = "Colle un lien YouTube, Dailymotion ou compatible yt-dlp.";
            return;
        }
        if (youtubeAudioTracks.length > 1 && selectedYoutubeAudioLanguages.length === 0) {
            youtubeError = "Sélectionne au moins une piste audio.";
            return;
        }
        var cookieBrowser = youtubeCookieCombo.currentValue;
        var payload = {
            "url": url,
            "folder": youtubeFolderField.text.trim(),
            "source_label": "YouTube",
            "config": {
                "source_mode": youtubeModeCombo.currentValue,
                "resolution": youtubeResolutionCombo.currentValue,
                "container": youtubeContainerCombo.currentValue,
                "subtitles": youtubeSubtitlesCombo.currentValue,
                "auto_subs": youtubeAutoSubs.checked,
                "embed_subs": youtubeEmbedSubs.checked,
                "embed_metadata": youtubeEmbedMetadata.checked,
                "embed_thumbnail": youtubeEmbedThumbnail.checked,
                "write_infojson": youtubeWriteInfoJson.checked,
                "filename": youtubeFilenameField.text.trim(),
                "cookies_browser": cookieBrowser ? cookieBrowser : null,
                "audio_languages": selectedYoutubeAudioLanguages
            }
        };
        request("POST", "/api/youtube/downloads", payload, function(status, body) {
            if (status === 201) {
                youtubeUrlField.text = "";
                youtubeFilenameField.text = "";
                root.page = "youtube";
                refreshState();
            } else {
                youtubeError = (body && body.error) ? body.error : "Impossible de démarrer le téléchargement.";
            }
        });
    }

    function youtubeJobStatusLine(job) {
        var parts = [];
        if (job.state === "downloading") {
            parts.push("Durée : " + formatDuration(job.elapsed_secs));
            parts.push("Taille : " + Number(job.size_mb || 0).toFixed(1) + " Mo");
        }
        if (job.progress) {
            parts.push(job.progress);
        }
        if (job.health) {
            parts.push("Santé : " + job.health);
        }
        if (job.state === "error" && job.error) {
            parts.push(job.error);
        }
        return parts.join(" — ");
    }

    function analyzeMusic() {
        musicError = "";
        var url = musicUrlField.text.trim();
        if (!url) {
            musicError = "Colle un lien YouTube Music, SoundCloud ou Bandcamp.";
            return;
        }
        analysisBusy = true;
        musicAlbum = null;
        selectedTrackIndexes = [];
        var cookieBrowser = musicCookieCombo.currentValue;
        request("POST", "/api/music/analyze", {
            "url": url,
            "cookies_browser": cookieBrowser ? cookieBrowser : null
        }, function(status, body) {
            analysisBusy = false;
            if (status === 200 && body && body.album) {
                musicAlbum = body.album;
                selectedTrackIndexes = musicAlbum.tracks.map(function(track) { return track.index; });
            } else {
                musicError = (body && body.error) ? body.error : "Analyse impossible.";
            }
        });
    }

    function isTrackSelected(index) {
        return selectedTrackIndexes.indexOf(index) !== -1;
    }

    function toggleTrack(index, checked) {
        var updated = selectedTrackIndexes.slice();
        if (checked) {
            if (updated.indexOf(index) === -1) {
                updated.push(index);
            }
        } else {
            updated = updated.filter(function(value) { return value !== index; });
        }
        selectedTrackIndexes = updated;
    }

    function startMusicDownload() {
        musicError = "";
        if (!musicAlbum) {
            musicError = "Analyse d’abord un lien musical.";
            return;
        }
        if (selectedTrackIndexes.length === 0) {
            musicError = "Sélectionne au moins une piste.";
            return;
        }
        var cookieBrowser = musicCookieCombo.currentValue;
        request("POST", "/api/music/download", {
            "album": musicAlbum,
            "destination_root": musicFolderField.text.trim(),
            "format_id": musicFormatCombo.currentValue,
            "quality": musicQualityField.text.trim() || "0",
            "embed_metadata": musicEmbedMetadata.checked,
            "embed_thumbnail": musicEmbedThumbnail.checked,
            "cookies_browser": cookieBrowser ? cookieBrowser : null,
            "selected_indexes": selectedTrackIndexes
        }, function(status, body) {
            if (status === 201) {
                root.page = "music";
                refreshState();
            } else {
                musicError = (body && body.error) ? body.error : "Impossible de démarrer le téléchargement musical.";
            }
        });
    }

    function musicJobStatusLine(job) {
        var parts = [];
        parts.push(job.completed_count + "/" + job.total_selected + " piste(s)");
        if (job.current_track) {
            parts.push(job.current_track + " — " + Math.round(job.current_progress) + "%");
        }
        if (job.state === "error" && job.error) {
            parts.push(job.error);
        } else if (job.tracks) {
            var failed = [];
            for (var index = 0; index < job.tracks.length; index++) {
                var track = job.tracks[index];
                if (track.selected && track.state === "error") {
                    failed.push(track.track && track.track.title ? track.track.title : "piste");
                }
            }
            if (failed.length > 0) {
                parts.push("échec : " + failed.join(", "));
            }
        }
        return parts.join(" — ");
    }

    function loadPlaylists() {
        playlistLoading = true;
        playlistError = "";
        playlistSelected = null;
        request("GET", "/api/playlists", null, function(status, body) {
            playlistLoading = false;
            if (status !== 200 || !body) {
                playlistError = (body && body.error) ? body.error : "Impossible de lire les listes locales.";
                return;
            }
            playlistDirectory = body.directory || "";
            playlistFiles = body.files || [];
            var flattened = [];
            for (var fileIndex = 0; fileIndex < playlistFiles.length; fileIndex++) {
                var file = playlistFiles[fileIndex];
                if (file.error && file.error.length > 0) {
                    playlistError = file.name + " : " + file.error;
                }
                for (var entryIndex = 0; entryIndex < file.entries.length; entryIndex++) {
                    var entry = file.entries[entryIndex];
                    flattened.push({
                        "title": entry.title,
                        "group": entry.group,
                        "url": entry.url,
                        "source": file.name
                    });
                }
            }
            playlistEntries = flattened;
        });
    }

    function safeFilename(name) {
        var cleaned = (name || "").replace(/[\\/:*?"<>|]/g, "_").replace(/\s+/g, " ").trim();
        cleaned = cleaned.replace(/^\.+/, "").replace(/\.+$/, "");
        if (cleaned.length > 120) {
            cleaned = cleaned.slice(0, 120);
        }
        return cleaned.length > 0 ? cleaned : "capture";
    }

    function usePlaylistEntry(entry, startNow) {
        if (!entry) {
            return;
        }
        urlField.text = entry.url;
        filenameField.text = root.safeFilename(entry.title);
        profileCombo.currentIndex = 0;
        root.page = "capture";
        if (startNow) {
            root.startCapture();
        }
    }

    function openCutDialog(job) {
        cutDialog.jobId = job.id;
        cutDialog.errorText = "";
        cutDialog.durationText = "Durée totale : calcul en cours…";
        cutStartField.text = "0";
        cutEndField.text = "";
        cutDialog.open();
        request("GET", "/api/captures/" + job.id + "/duration", null, function(status, body) {
            if (status === 200 && body && body.duration !== null) {
                cutDialog.durationText = "Durée totale : " + formatTimecode(body.duration);
                if (!cutEndField.text.trim()) {
                    cutEndField.text = formatTimecode(body.duration);
                }
            } else {
                cutDialog.durationText = "Durée totale inconnue (ffprobe indisponible).";
            }
        });
    }

    function submitCut() {
        cutDialog.errorText = "";
        if (!cutStartField.text.trim() || !cutEndField.text.trim()) {
            cutDialog.errorText = "Renseigne le début et la fin.";
            return;
        }
        request("POST", "/api/captures/" + cutDialog.jobId + "/cut", {
            "start": cutStartField.text,
            "end": cutEndField.text
        }, function(status, body) {
            if (status === 200) {
                cutDialog.close();
                notice = "Découpe lancée — le fichier coupé apparaîtra sur la ligne de la capture.";
                refreshState();
            } else {
                cutDialog.errorText = (body && body.error) ? body.error : "Découpe impossible.";
            }
        });
    }

    function jobStatusLine(job) {
        var parts = [];
        if (job.state === "recording" || job.state === "reconnecting") {
            parts.push("Durée : " + formatDuration(job.elapsed_secs));
            parts.push("Taille : " + Number(job.size_mb || 0).toFixed(1) + " Mo");
        }
        if (job.video_bitrate_kbps) {
            parts.push("Débit : " + job.video_bitrate_kbps + " kb/s");
        }
        if (job.stream_health && job.stream_health !== "Non analysé") {
            parts.push("Santé : " + job.stream_health);
        }
        if (job.state === "error" && job.error) {
            parts.push(job.error);
        }
        return parts.join(" — ");
    }

    function jobPreviewPath(job) {
        return job.preview_file || job.final_file || "";
    }

    function currentJob(jobId) {
        for (var index = 0; index < jobs.length; index++) {
            if (jobs[index].id === jobId) {
                return jobs[index];
            }
        }
        return null;
    }

    function toolsSummary() {
        var parts = [];
        parts.push(tools.streamlink ? "Streamlink : " + (tools.streamlink_version || "installé") : "Streamlink : introuvable");
        parts.push(tools.ffmpeg ? "FFmpeg : installé" : "FFmpeg : introuvable");
        parts.push(tools.ffprobe ? "FFprobe : installé" : "FFprobe : introuvable");
        return parts.join("  ·  ");
    }

    function openPreview(job) {
        var path = jobPreviewPath(job);
        if (!path) {
            notice = "Aucun fichier à afficher pour le moment.";
            return;
        }
        previewJobId = job.id;
        previewJobLabel = job.label;
        previewPath = path;
        previewPlayer.stop();
        previewPlayer.source = toFileUrl(path);
        previewPlayer.play();
        previewWindow.visible = true;
    }

    function reloadPreview() {
        if (!previewWindow.visible || !previewPath) {
            return;
        }
        previewPlayer.stop();
        previewPlayer.source = "";
        previewPlayer.source = toFileUrl(previewPath);
        previewPlayer.play();
    }

    function previewFollowsLive() {
        var job = currentJob(previewJobId);
        return job !== null && isActiveState(job.state);
    }

    Timer {
        interval: 700
        running: true
        repeat: true
        onTriggered: {
            refreshState();
            refreshLogs();
        }
    }

    Timer {
        interval: 1000
        running: true
        repeat: true
        onTriggered: root.clockText = Qt.formatDateTime(new Date(), "hh:mm:ss")
    }

    Timer {
        id: autoTestTimer
        interval: 900
        repeat: false
        onTriggered: root.autoTestLink()
    }

    Component.onCompleted: {
        refreshState();
        refreshLogs();
    }

    component Card: Rectangle {
        id: card
        radius: 12
        color: palette.base
        border.color: palette.mid
        border.width: 1
        implicitHeight: cardBody.implicitHeight + 36
        implicitWidth: cardBody.implicitWidth + 36
        default property alias contentData: cardBody.data
        property alias title: cardTitle.text

        ColumnLayout {
            id: cardBody
            anchors.fill: parent
            anchors.margins: 18
            spacing: 10

            Label {
                id: cardTitle
                Layout.fillWidth: true
                font.bold: true
                font.pixelSize: 15
            }
        }
    }

    component JobCard: Rectangle {
        id: jobCard
        property var job
        Layout.fillWidth: true
        Layout.preferredHeight: jobColumn.implicitHeight + 28
        radius: 8
        color: palette.base
        border.color: palette.mid
        border.width: 1

        ColumnLayout {
            id: jobColumn
            anchors.fill: parent
            anchors.margins: 14
            spacing: 6

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Label {
                    text: jobCard.job.label
                    font.bold: true
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                Label {
                    visible: jobCard.job.active_backend.length > 0
                    text: jobCard.job.active_backend || ""
                    opacity: 0.65
                }
                Label {
                    text: jobCard.job.state_label
                    font.bold: true
                    color: jobCard.job.state === "error" ? "tomato"
                         : (jobCard.job.state === "finished" ? "mediumseagreen" : palette.text)
                }
            }

            Label {
                Layout.fillWidth: true
                visible: text.length > 0
                text: root.jobStatusLine(jobCard.job)
                wrapMode: Text.Wrap
                opacity: 0.8
            }

            Label {
                Layout.fillWidth: true
                visible: jobCard.job.last_health_report.length > 0
                text: jobCard.job.last_health_report || ""
                wrapMode: Text.Wrap
                opacity: 0.72
            }

            Label {
                Layout.fillWidth: true
                visible: jobCard.job.auto_headers === true
                text: "En-têtes HTTP automatiques appliqués"
                wrapMode: Text.Wrap
                opacity: 0.65
                font.pixelSize: 12
            }

            Label {
                Layout.fillWidth: true
                visible: jobCard.job.cut_file.length > 0
                text: "Fichier coupé : " + jobCard.job.cut_file
                wrapMode: Text.Wrap
                opacity: 0.72
            }

            Flow {
                Layout.fillWidth: true
                spacing: 8

                Button {
                    text: "Voir la chaîne"
                    visible: root.jobPreviewPath(jobCard.job).length > 0
                    onClicked: root.openPreview(jobCard.job)
                }
                Button {
                    text: "Stop"
                    visible: jobCard.job.state === "recording" || jobCard.job.state === "reconnecting"
                    onClicked: root.postAction("/api/captures/" + jobCard.job.id + "/stop", {})
                }
                Button {
                    text: "Annuler la programmation"
                    visible: jobCard.job.state === "pending"
                    onClicked: root.postAction("/api/captures/" + jobCard.job.id + "/stop", {})
                }
                Button {
                    text: "Vérifier le TS"
                    visible: jobCard.job.state === "decision_remux"
                    onClicked: root.postAction("/api/captures/" + jobCard.job.id + "/decision", { "choice": "verify" })
                }
                Button {
                    text: "Remuxer directement"
                    visible: jobCard.job.state === "decision_remux"
                    onClicked: root.postAction("/api/captures/" + jobCard.job.id + "/decision", { "choice": "remux_directly" })
                }
                Button {
                    text: "Continuer le remux"
                    visible: jobCard.job.state === "decision_post_verify"
                    onClicked: root.postAction("/api/captures/" + jobCard.job.id + "/decision", { "choice": "continue_remux" })
                }
                Button {
                    text: "Conserver le TS"
                    visible: jobCard.job.state === "decision_post_verify"
                    onClicked: root.postAction("/api/captures/" + jobCard.job.id + "/decision", { "choice": "keep_ts" })
                }
                Button {
                    text: "Remuxer en MKV"
                    visible: jobCard.job.state === "decision_mkv"
                    onClicked: root.postAction("/api/captures/" + jobCard.job.id + "/decision", { "choice": "try_mkv" })
                }
                Button {
                    text: "Garder le TS"
                    visible: jobCard.job.state === "decision_mkv"
                    onClicked: root.postAction("/api/captures/" + jobCard.job.id + "/decision", { "choice": "keep_ts" })
                }
                Button {
                    text: "Ouvrir le dossier"
                    visible: jobCard.job.final_file.length > 0 && root.isActiveState(jobCard.job.state) === false
                    onClicked: {
                        var path = jobCard.job.final_file;
                        var slash = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
                        Qt.openUrlExternally(root.toFileUrl(slash > 0 ? path.substring(0, slash) : path));
                    }
                }
                Button {
                    text: "Couper cette vidéo…"
                    visible: jobCard.job.state === "finished" && jobCard.job.final_file.length > 0
                    onClicked: root.openCutDialog(jobCard.job)
                }
                Button {
                    text: "Retirer de la liste"
                    visible: jobCard.job.state === "finished" || jobCard.job.state === "cancelled" || jobCard.job.state === "error"
                    onClicked: root.postAction("/api/captures/" + jobCard.job.id + "/remove", {})
                }
            }
        }
    }

    component YoutubeJobCard: Rectangle {
        id: youtubeCard
        property var job
        Layout.fillWidth: true
        Layout.preferredHeight: youtubeColumn.implicitHeight + 28
        radius: 8
        color: palette.base
        border.color: palette.mid
        border.width: 1

        ColumnLayout {
            id: youtubeColumn
            anchors.fill: parent
            anchors.margins: 14
            spacing: 6

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Label {
                    text: youtubeCard.job.label
                    font.bold: true
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                Label {
                    text: youtubeCard.job.source_label || "YouTube"
                    opacity: 0.65
                }
                Label {
                    text: youtubeCard.job.state_label
                    font.bold: true
                    color: youtubeCard.job.state === "error" ? "tomato"
                         : (youtubeCard.job.state === "finished" ? "mediumseagreen"
                         : (youtubeCard.job.state === "cancelled" ? "orange" : palette.text))
                }
            }

            Label {
                Layout.fillWidth: true
                visible: text.length > 0
                text: root.youtubeJobStatusLine(youtubeCard.job)
                wrapMode: Text.Wrap
                opacity: 0.8
            }

            Label {
                Layout.fillWidth: true
                visible: youtubeCard.job.last_health_report.length > 0
                text: youtubeCard.job.last_health_report || ""
                wrapMode: Text.Wrap
                opacity: 0.7
            }

            Label {
                Layout.fillWidth: true
                visible: youtubeCard.job.final_file.length > 0
                text: "Fichier : " + youtubeCard.job.final_file
                wrapMode: Text.Wrap
                opacity: 0.7
            }

            Flow {
                Layout.fillWidth: true
                spacing: 8

                Button {
                    text: "Arrêter"
                    visible: youtubeCard.job.state === "pending" || youtubeCard.job.state === "downloading"
                    onClicked: root.postAction("/api/youtube/downloads/" + youtubeCard.job.id + "/cancel", {})
                }
                Button {
                    text: "Ouvrir le fichier"
                    visible: youtubeCard.job.final_file.length > 0
                    onClicked: Qt.openUrlExternally(root.toFileUrl(youtubeCard.job.final_file))
                }
                Button {
                    text: "Ouvrir le dossier"
                    visible: youtubeCard.job.state === "finished" || youtubeCard.job.state === "cancelled" || youtubeCard.job.state === "error"
                    onClicked: Qt.openUrlExternally(root.toFileUrl(youtubeCard.job.folder))
                }
                Button {
                    text: "Retirer de la liste"
                    visible: youtubeCard.job.state === "finished" || youtubeCard.job.state === "cancelled" || youtubeCard.job.state === "error"
                    onClicked: root.postAction("/api/youtube/downloads/" + youtubeCard.job.id + "/remove", {})
                }
            }
        }
    }

    component MusicJobCard: Rectangle {
        id: musicCard
        property var job
        Layout.fillWidth: true
        Layout.preferredHeight: musicColumn.implicitHeight + 28
        radius: 8
        color: palette.base
        border.color: palette.mid
        border.width: 1

        ColumnLayout {
            id: musicColumn
            anchors.fill: parent
            anchors.margins: 14
            spacing: 6

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Label {
                    text: musicCard.job.album.title
                    font.bold: true
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                Label {
                    visible: musicCard.job.album.artist.length > 0
                    text: musicCard.job.album.artist
                    opacity: 0.65
                }
                Label {
                    text: musicCard.job.state_label
                    font.bold: true
                    color: musicCard.job.state === "error" ? "tomato"
                         : (musicCard.job.state === "finished" ? "mediumseagreen"
                         : (musicCard.job.state === "cancelled" ? "orange" : palette.text))
                }
            }

            Label {
                Layout.fillWidth: true
                visible: text.length > 0
                text: root.musicJobStatusLine(musicCard.job)
                wrapMode: Text.Wrap
                opacity: 0.8
            }

            ProgressBar {
                Layout.fillWidth: true
                visible: musicCard.job.state === "pending" || musicCard.job.state === "downloading"
                from: 0
                to: 1
                value: musicCard.job.total_selected > 0
                       ? (musicCard.job.completed_count + musicCard.job.current_progress / 100) / musicCard.job.total_selected
                       : 0
            }

            Flow {
                Layout.fillWidth: true
                spacing: 8

                Button {
                    text: "Arrêter"
                    visible: musicCard.job.state === "pending" || musicCard.job.state === "downloading"
                    onClicked: root.postAction("/api/music/downloads/" + musicCard.job.id + "/cancel", {})
                }
                Button {
                    text: "Ouvrir le dossier"
                    visible: musicCard.job.state === "finished" || musicCard.job.state === "cancelled" || musicCard.job.state === "error"
                    onClicked: Qt.openUrlExternally(root.toFileUrl(musicCard.job.destination_root))
                }
                Button {
                    text: "Retirer de la liste"
                    visible: musicCard.job.state === "finished" || musicCard.job.state === "cancelled" || musicCard.job.state === "error"
                    onClicked: root.postAction("/api/music/downloads/" + musicCard.job.id + "/remove", {})
                }
            }
        }
    }

    header: ToolBar {
        background: Rectangle {
            color: "#0b1017"
            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: 1
                color: "#1f2a38"
            }
        }
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            spacing: 12

            Image {
                source: root.assetUrl("kagestream.png")
                sourceSize.width: 26
                sourceSize.height: 26
                Layout.preferredWidth: 26
                Layout.preferredHeight: 26
                fillMode: Image.PreserveAspectFit
            }

            Label {
                text: "KageStream"
                font.bold: true
                font.pixelSize: 19
            }
            Label {
                text: "Rust + Qt"
                opacity: 0.6
            }
            Label {
                visible: root.activeJobs.length > 0
                text: root.activeJobs.length + " capture(s) active(s)"
                color: "mediumseagreen"
            }
            Item { Layout.fillWidth: true }
            Label {
                text: root.clockText
                opacity: 0.75
                font.family: "monospace"
            }
        }
    }

    footer: ToolBar {
        visible: root.notice.length > 0
        background: Rectangle { color: "#0b1017" }
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 8
            Label {
                Layout.fillWidth: true
                text: root.notice
                color: "tomato"
                elide: Text.ElideRight
            }
            Button {
                text: "OK"
                onClicked: root.notice = ""
            }
        }
    }

    RowLayout {
        id: mainSurface
        anchors.fill: parent
        spacing: 0

        Rectangle {
            Layout.preferredWidth: 210
            Layout.fillHeight: true
            color: "#0b1017"

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 12
                spacing: 6

                Label {
                    text: "Navigation"
                    opacity: 0.45
                    font.pixelSize: 11
                    font.bold: true
                    font.letterSpacing: 1.1
                    font.capitalization: Font.AllUppercase
                    Layout.leftMargin: 8
                }

                Repeater {
                    model: [
                        { "id": "capture", "label": "Capturer", "icon": "icons/nav-capture.svg", "count": 0 },
                        { "id": "captures", "label": "Captures", "icon": "icons/nav-captures.svg", "count": root.activeJobs.length + root.pendingJobs.length },
                        { "id": "youtube", "label": "YouTube", "icon": "icons/nav-youtube.svg", "count": root.youtubeActiveJobs.length },
                        { "id": "music", "label": "Musique", "icon": "icons/nav-music.svg", "count": root.musicActiveJobs.length },
                        { "id": "playlists", "label": "Listes", "icon": "icons/nav-playlists.svg", "count": 0 },
                        { "id": "logs", "label": "Journal", "icon": "icons/nav-logs.svg", "count": 0 },
                        { "id": "tools", "label": "Outils", "icon": "icons/nav-tools.svg", "count": 0 }
                    ]
                    delegate: Button {
                        id: sidebarButton
                        Layout.fillWidth: true
                        Layout.preferredHeight: 42
                        text: modelData.label + (modelData.count > 0 ? "  (" + modelData.count + ")" : "")
                        icon.source: root.assetUrl(modelData.icon)
                        icon.width: 18
                        icon.height: 18
                        display: AbstractButton.TextBesideIcon
                        leftPadding: 10
                        rightPadding: 10
                        spacing: 10
                        highlighted: root.page === modelData.id
                        onClicked: {
                            root.page = modelData.id;
                            if (modelData.id === "playlists") {
                                root.loadPlaylists();
                            }
                        }

                        background: Rectangle {
                            radius: 8
                            color: sidebarButton.highlighted ? palette.highlight : (sidebarButton.hovered ? palette.alternateBase : "transparent")
                            border.color: sidebarButton.highlighted ? palette.highlight : "transparent"
                        }
                    }
                }

                Item { Layout.fillHeight: true }

                Label {
                    Layout.fillWidth: true
                    text: root.tools.ffmpeg ? "FFmpeg prêt" : "FFmpeg introuvable"
                    color: root.tools.ffmpeg ? "mediumseagreen" : "tomato"
                    font.pixelSize: 12
                    Layout.leftMargin: 8
                }
                Label {
                    Layout.fillWidth: true
                    text: "v0.11.0 — cœur Rust"
                    opacity: 0.5
                    font.pixelSize: 11
                    Layout.leftMargin: 8
                }
            }
        }

        Rectangle {
            Layout.preferredWidth: 1
            Layout.fillHeight: true
            color: palette.mid
        }

        StackLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: root.page === "capture" ? 0
                        : (root.page === "captures" ? 1
                        : (root.page === "youtube" ? 2
                        : (root.page === "music" ? 3
                        : (root.page === "playlists" ? 4
                        : (root.page === "logs" ? 5 : 6)))))

            Item {
                id: capturePage
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 24
                    spacing: 14

                    Label { text: "Capturer"; font.pixelSize: 24; font.bold: true }
                    Label {
                        text: "Twitch, IPTV, HLS, MPEG-TS et autres sources compatibles Streamlink ou FFmpeg."
                        opacity: 0.7
                    }
                    Label {
                        Layout.fillWidth: true
                        text: root.toolsSummary()
                        wrapMode: Text.Wrap
                        color: root.tools.ffmpeg ? palette.text : "tomato"
                        font.pixelSize: 12
                    }

                    ScrollView {
                        id: captureScroll
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true

                        ColumnLayout {
                            width: captureScroll.width - 14
                            spacing: 14

                            Card {
                                Layout.fillWidth: true
                                title: "Source"

                                TextField {
                                    id: urlField
                                    Layout.fillWidth: true
                                    placeholderText: "Colle un lien Twitch, IPTV, HLS ou MPEG-TS…"
                                    selectByMouse: true
                                    onTextChanged: {
                                        root.testRequestId++;
                                        root.testing = false;
                                        root.testFailed = false;
                                        root.testResult = "";
                                        root.captureAudioTracks = [];
                                        root.selectedCaptureAudioKeys = [];
                                        if (text.trim().length > 0) {
                                            autoTestTimer.restart();
                                        } else {
                                            autoTestTimer.stop();
                                        }
                                    }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    opacity: 0.62
                                    text: "Chaque clic sur « Enregistrer » démarre une capture séparée. Les sources sont testées automatiquement et les en-têtes de secours ajoutés si nécessaire. Les captures en cours sont visibles dans l’onglet Captures."
                                }
                                Label {
                                    Layout.fillWidth: true
                                    visible: root.testing || root.testResult.length > 0
                                    text: root.testResult
                                    wrapMode: Text.Wrap
                                    color: root.testing ? palette.text
                                                         : (root.testFailed ? "tomato" : "mediumseagreen")
                                    opacity: root.testing ? 0.75 : 1
                                    font.pixelSize: 12
                                }
                            }

                            Card {
                                Layout.fillWidth: true
                                title: "Format"

                                GridLayout {
                                    Layout.fillWidth: true
                                    columns: 2
                                    columnSpacing: 12
                                    rowSpacing: 10

                                    Label { text: "Qualité"; Layout.preferredWidth: 140 }
                                    TextField {
                                        id: qualityField
                                        Layout.fillWidth: true
                                        text: "best"
                                        placeholderText: "best, 1080p60, 720p, source…"
                                    }

                                    Label { text: "Codecs Twitch" }
                                    ComboBox {
                                        id: twitchCombo
                                        Layout.fillWidth: true
                                        textRole: "label"
                                        valueRole: "value"
                                        currentIndex: 0
                                        model: [
                                            { "label": "H.264 uniquement — compatibilité maximale", "value": "h264" },
                                            { "label": "H.264 + AV1 — hautes qualités autorisées", "value": "av1" },
                                            { "label": "Tous — H.264, HEVC et AV1", "value": "all" }
                                        ]
                                    }

                                    Label { text: "Débit vidéo" }
                                    ComboBox {
                                        id: bitrateCombo
                                        Layout.fillWidth: true
                                        textRole: "label"
                                        valueRole: "value"
                                        currentIndex: 0
                                        model: [
                                            { "label": "12 000 kb/s", "value": 12000 },
                                            { "label": "20 000 kb/s", "value": 20000 }
                                        ]
                                    }

                                    Label { text: "Traitement final" }
                                    ComboBox {
                                        id: profileCombo
                                        Layout.fillWidth: true
                                        textRole: "label"
                                        valueRole: "value"
                                        currentIndex: 0
                                        model: [
                                            { "label": "Original — sans conversion, recommandé", "value": "copy" },
                                            { "label": "Convertir après capture — H.264 + AAC", "value": "h264_aac" },
                                            { "label": "Convertir après capture — AV1 + Opus (lent)", "value": "av1_opus" }
                                        ]
                                    }

                                    Label { text: "Conteneur" }
                                    ComboBox {
                                        id: formatCombo
                                        Layout.fillWidth: true
                                        textRole: "label"
                                        valueRole: "value"
                                        currentIndex: 0
                                        model: [
                                            { "label": "MPEG-TS — sans remux", "value": "ts" },
                                            { "label": "MKV", "value": "mkv" },
                                            { "label": "MP4", "value": "mp4" }
                                        ]
                                    }

                                    Label { text: "Nom du fichier" }
                                    TextField {
                                        id: filenameField
                                        Layout.fillWidth: true
                                        placeholderText: "Nom sans extension — optionnel"
                                    }

                                    Label { text: "Dossier de sortie" }
                                    TextField {
                                        id: folderField
                                        Layout.fillWidth: true
                                        placeholderText: "Dossier courant si vide"
                                    }
                                }

                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    opacity: 0.62
                                    text: "La capture encode la vidéo en H.264 au débit choisi (12 000 kb/s par défaut). L’audio et les sous-titres sont conservés. La préférence de codec ne concerne que Twitch. Les profils de conversion restent appliqués après la capture."
                                }
                                Label {
                                    Layout.fillWidth: true
                                    visible: root.captureAudioTracks.length > 1
                                    wrapMode: Text.Wrap
                                    text: "Plusieurs langues audio sont disponibles. Coche une piste ou plusieurs."
                                    opacity: 0.75
                                }
                                Repeater {
                                    model: root.captureAudioTracks.length > 1 ? root.captureAudioTracks : []
                                    delegate: CheckBox {
                                        Layout.fillWidth: true
                                        text: modelData.label
                                        checked: root.selectedCaptureAudioKeys.indexOf(root.captureAudioKey(modelData)) !== -1
                                        onToggled: root.toggleCaptureAudio(root.captureAudioKey(modelData), checked)
                                    }
                                }
                            }

                            Card {
                                Layout.fillWidth: true
                                title: "En-têtes HTTP (optionnel)"

                                TextArea {
                                    id: headersArea
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: 116
                                    placeholderText: "Referer: https://exemple.test/\nOrigin: https://exemple.test\nCookie: session=…"
                                    wrapMode: TextEdit.Wrap
                                    font.family: "monospace"
                                    selectByMouse: true
                                }

                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    opacity: 0.68
                                    text: "Un en-tête par ligne, au format « Nom: valeur ». Ces valeurs restent prioritaires et sont envoyées à Streamlink et à FFmpeg. Si le lien résiste, KageStream réessaie automatiquement avec un profil navigateur (User-Agent, Referer et Origin) sans que tu aies à intervenir. Twitch garde son propre User-Agent sauf si tu le remplaces explicitement. Les valeurs sensibles sont masquées dans le journal."
                                }
                            }

                            Card {
                                Layout.fillWidth: true
                                title: "Programmation"

                                GridLayout {
                                    Layout.fillWidth: true
                                    columns: 2
                                    columnSpacing: 12
                                    rowSpacing: 10

                                    Label { text: "Heure de début"; Layout.preferredWidth: 140 }
                                    TextField {
                                        id: scheduleStartField
                                        Layout.fillWidth: true
                                        placeholderText: "HH:MM ou HH:MM:SS"
                                    }
                                    Label { text: "Heure de fin" }
                                    TextField {
                                        id: scheduleEndField
                                        Layout.fillWidth: true
                                        placeholderText: "HH:MM ou HH:MM:SS"
                                    }
                                }

                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    opacity: 0.65
                                    text: "Ajoute plusieurs créneaux sur la même chaîne, puis programme-les ensemble. Chaque créneau devient une capture séparée. Sans liste, Programmer utilise les heures saisies. La capture démarre à la prochaine occurrence de l’heure de début et s’arrête à l’heure de fin suivante (le lendemain si nécessaire)."
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 10
                                    Button {
                                        text: "Ajouter le créneau"
                                        enabled: urlField.text.trim().length > 0
                                        onClicked: root.addScheduleSlot()
                                    }
                                    Button {
                                        text: "Programmer"
                                        enabled: urlField.text.trim().length > 0 && root.tools.ffmpeg !== null && (root.tools.streamlink !== null || root.tools.ffmpeg !== null)
                                        onClicked: root.scheduleCapture()
                                    }
                                }
                                Repeater {
                                    model: root.scheduleSlots
                                    delegate: RowLayout {
                                        Layout.fillWidth: true
                                        Label {
                                            Layout.fillWidth: true
                                            text: (index + 1) + ". " + modelData.label
                                        }
                                        Button {
                                            text: "Retirer"
                                            onClicked: root.removeScheduleSlot(index)
                                        }
                                    }
                                }
                            }

                            Label {
                                Layout.fillWidth: true
                                visible: root.formError.length > 0
                                text: root.formError
                                color: "tomato"
                                wrapMode: Text.Wrap
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 10

                                Button {
                                    text: "Enregistrer"
                                    highlighted: true
                                    enabled: urlField.text.trim().length > 0 && root.tools.ffmpeg !== null && (root.tools.streamlink !== null || root.tools.ffmpeg !== null)
                                    onClicked: root.startCapture()
                                }
                                Button {
                                    text: "Tester le lien"
                                    enabled: !root.testing && urlField.text.trim().length > 0
                                    onClicked: root.testLink()
                                }
                                Button {
                                    text: "Actualiser les outils"
                                    onClicked: root.postAction("/api/tools/refresh", {})
                                }
                                Item { Layout.fillWidth: true }
                            }
                        }
                    }
                }
            }

            Item {
                id: capturesPage
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 24
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: "Captures"; font.pixelSize: 24; font.bold: true }
                        Item { Layout.fillWidth: true }
                        Button {
                            text: "Vider les terminées"
                            enabled: root.doneJobs.length > 0
                            onClicked: root.postAction("/api/captures/clear-finished", {})
                        }
                    }
                    Label {
                        text: "Plusieurs captures peuvent tourner en même temps. L’aperçu lit le fichier en cours d’écriture et suit le direct."
                        opacity: 0.7
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                    }

                    ScrollView {
                        id: capturesScroll
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true

                        ColumnLayout {
                            width: capturesScroll.width - 14
                            spacing: 10

                            Label {
                                visible: root.activeJobs.length > 0
                                text: "En cours"
                                font.bold: true
                                opacity: 0.75
                            }
                            Repeater {
                                model: root.activeJobs
                                delegate: JobCard { job: modelData }
                            }

                            Label {
                                visible: root.pendingJobs.length > 0
                                text: "Programmées"
                                font.bold: true
                                opacity: 0.75
                            }
                            Repeater {
                                model: root.pendingJobs
                                delegate: JobCard { job: modelData }
                            }

                            Label {
                                visible: root.doneJobs.length > 0
                                text: "Terminées"
                                font.bold: true
                                opacity: 0.75
                            }
                            Repeater {
                                model: root.doneJobs
                                delegate: JobCard { job: modelData }
                            }

                            Label {
                                visible: root.jobs.length === 0
                                Layout.fillWidth: true
                                Layout.topMargin: 30
                                horizontalAlignment: Text.AlignHCenter
                                text: "Aucune capture pour le moment. Lance un flux depuis l’onglet Capturer."
                                opacity: 0.6
                            }
                        }
                    }
                }
            }

            Item {
                id: youtubePage
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 24
                    spacing: 12

                    Label { text: "YouTube"; font.pixelSize: 24; font.bold: true }
                    Label {
                        text: "Télécharge une vidéo, une playlist ou un live via yt-dlp, avec fusion vidéo + audio par FFmpeg."
                        opacity: 0.7
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                    }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        text: root.youtubeToolsSummary()
                        font.pixelSize: 12
                        color: root.tools.ytdlp ? palette.text : "tomato"
                    }

                    ScrollView {
                        id: youtubeScroll
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true

                        ColumnLayout {
                            width: youtubeScroll.width - 14
                            spacing: 12

                            Card {
                                Layout.fillWidth: true
                                title: "Source"
                                TextField {
                                    id: youtubeUrlField
                                    Layout.fillWidth: true
                                    placeholderText: "Colle un lien YouTube, Dailymotion ou compatible yt-dlp…"
                                    selectByMouse: true
                                    onTextChanged: {
                                        if (root.youtubeAnalysis !== null) {
                                            root.youtubeAnalysis = null;
                                            root.youtubeAudioTracks = [];
                                            root.selectedYoutubeAudioLanguages = [];
                                            root.youtubeSubtitleOptions = root.defaultYoutubeSubtitleOptions();
                                            youtubeSubtitlesCombo.currentIndex = 0;
                                        }
                                    }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    opacity: 0.62
                                    text: "Chaque téléchargement tourne dans son propre processus. Les téléchargements actifs et terminés sont listés plus bas."
                                }
                            }

                            Card {
                                Layout.fillWidth: true
                                visible: root.youtubeAnalysis !== null
                                title: root.youtubeAnalysis
                                       ? "Analyse — " + root.youtubeAnalysis.title
                                       : "Analyse"

                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    text: root.youtubeAnalysis ? root.youtubeAnalysis.uploader : ""
                                    opacity: 0.75
                                }
                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    text: root.youtubeAnalysis
                                          ? root.youtubeAnalysisKind(root.youtubeAnalysis)
                                            + " — résolution max : "
                                            + (root.youtubeAnalysis.max_height ? root.youtubeAnalysis.max_height + "p" : "inconnue")
                                            + " — durée : "
                                            + (root.youtubeAnalysis.duration ? root.formatDuration(root.youtubeAnalysis.duration) : "inconnue")
                                          : ""
                                    opacity: 0.75
                                }
                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    text: root.youtubeAnalysis
                                          ? "Sous-titres : " + root.youtubeAnalysis.manual_subtitles
                                            + " manuel(s), " + root.youtubeAnalysis.automatic_subtitles
                                            + " automatique(s) — tags : " + root.youtubeAnalysis.tags_count
                                          : ""
                                    opacity: 0.75
                                }
                                Label {
                                    Layout.fillWidth: true
                                    visible: root.youtubeAudioTracks.length > 1
                                    wrapMode: Text.Wrap
                                    text: "Plusieurs langues audio sont disponibles. Coche une piste ou plusieurs."
                                    opacity: 0.75
                                }
                                Repeater {
                                    model: root.youtubeAudioTracks.length > 1 ? root.youtubeAudioTracks : []
                                    delegate: CheckBox {
                                        Layout.fillWidth: true
                                        text: modelData.label
                                        checked: root.selectedYoutubeAudioLanguages.indexOf(modelData.language) !== -1
                                        onToggled: root.toggleYoutubeAudio(modelData.language, checked)
                                    }
                                }
                            }

                            Card {
                                Layout.fillWidth: true
                                title: "Format"

                                GridLayout {
                                    Layout.fillWidth: true
                                    columns: 2
                                    columnSpacing: 12
                                    rowSpacing: 10

                                    Label { text: "Type"; Layout.preferredWidth: 140 }
                                    ComboBox {
                                        id: youtubeModeCombo
                                        Layout.fillWidth: true
                                        textRole: "label"
                                        valueRole: "value"
                                        currentIndex: 0
                                        model: [
                                            { "label": "Vidéo (YouTube / Dailymotion)", "value": "youtube_video" },
                                            { "label": "Playlist complète", "value": "youtube_playlist" },
                                            { "label": "Live — à partir de maintenant", "value": "youtube_live" },
                                            { "label": "Live — depuis le début (expérimental)", "value": "youtube_live_start" }
                                        ]
                                    }

                                    Label { text: "Résolution" }
                                    ComboBox {
                                        id: youtubeResolutionCombo
                                        Layout.fillWidth: true
                                        textRole: "label"
                                        valueRole: "value"
                                        currentIndex: 0
                                        model: [
                                            { "label": "Meilleure disponible — sans limite", "value": "best" },
                                            { "label": "Jusqu’à 4320p / 8K", "value": "4320" },
                                            { "label": "Jusqu’à 2160p / 4K", "value": "2160" },
                                            { "label": "Jusqu’à 1440p", "value": "1440" },
                                            { "label": "Jusqu’à 1080p", "value": "1080" },
                                            { "label": "Jusqu’à 720p", "value": "720" },
                                            { "label": "Jusqu’à 480p", "value": "480" },
                                            { "label": "Jusqu’à 360p", "value": "360" }
                                        ]
                                    }

                                    Label { text: "Conteneur" }
                                    ComboBox {
                                        id: youtubeContainerCombo
                                        Layout.fillWidth: true
                                        textRole: "label"
                                        valueRole: "value"
                                        currentIndex: 0
                                        model: [
                                            { "label": "MKV — recommandé", "value": "mkv" },
                                            { "label": "MP4", "value": "mp4" }
                                        ]
                                    }

                                    Label { text: "Sous-titres" }
                                    ComboBox {
                                        id: youtubeSubtitlesCombo
                                        Layout.fillWidth: true
                                        textRole: "label"
                                        valueRole: "value"
                                        currentIndex: 0
                                        model: root.youtubeSubtitleOptions
                                        onActivated: function(index) {
                                            var option = root.youtubeSubtitleOptions[index];
                                            if (option && option.automatic) {
                                                youtubeAutoSubs.checked = true;
                                            }
                                        }
                                    }

                                    Label { text: "Nom du fichier" }
                                    TextField {
                                        id: youtubeFilenameField
                                        Layout.fillWidth: true
                                        placeholderText: "Optionnel — sinon titre et identifiant yt-dlp"
                                    }

                                    Label { text: "Dossier de sortie" }
                                    TextField {
                                        id: youtubeFolderField
                                        Layout.fillWidth: true
                                        placeholderText: "Dossier courant si vide"
                                    }
                                }
                            }

                            Card {
                                Layout.fillWidth: true
                                title: "Options"

                                GridLayout {
                                    Layout.fillWidth: true
                                    columns: 2
                                    columnSpacing: 20
                                    rowSpacing: 2

                                    CheckBox {
                                        id: youtubeAutoSubs
                                        text: "Inclure les sous-titres automatiques"
                                    }
                                    CheckBox {
                                        id: youtubeEmbedSubs
                                        text: "Intégrer les sous-titres à la vidéo"
                                        checked: true
                                    }
                                    CheckBox {
                                        id: youtubeEmbedMetadata
                                        text: "Intégrer les métadonnées et les tags"
                                        checked: true
                                    }
                                    CheckBox {
                                        id: youtubeEmbedThumbnail
                                        text: "Intégrer la miniature"
                                        checked: true
                                    }
                                    CheckBox {
                                        id: youtubeWriteInfoJson
                                        text: "Conserver les tags complets (.info.json)"
                                        checked: true
                                    }
                                }

                                GridLayout {
                                    Layout.fillWidth: true
                                    columns: 2
                                    columnSpacing: 12

                                    Label { text: "Cookies navigateur"; Layout.preferredWidth: 140 }
                                    ComboBox {
                                        id: youtubeCookieCombo
                                        Layout.fillWidth: true
                                        textRole: "label"
                                        valueRole: "value"
                                        model: root.cookieBrowserOptions
                                        currentIndex: 0
                                    }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    opacity: 0.62
                                    text: "Les cookies ne sont transmis que pour les URL YouTube. En cas de blocage anti-robot, KageStream relance une fois avec le premier navigateur détecté."
                                }
                            }

                            Label {
                                Layout.fillWidth: true
                                visible: root.youtubeError.length > 0
                                text: root.youtubeError
                                color: "tomato"
                                wrapMode: Text.Wrap
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 10
                                Button {
                                    text: root.youtubeAnalyzing ? "Analyse en cours…" : "Analyser le lien"
                                    enabled: !root.youtubeAnalyzing && youtubeUrlField.text.trim().length > 0 && root.tools.ytdlp !== null
                                    onClicked: root.analyzeYoutube()
                                }
                                Button {
                                    text: "Télécharger"
                                    highlighted: true
                                    enabled: youtubeUrlField.text.trim().length > 0 && root.tools.ytdlp !== null
                                    onClicked: root.startYoutubeDownload()
                                }
                                Button {
                                    text: "Annuler tout"
                                    enabled: root.youtubeActiveJobs.length > 0
                                    onClicked: root.postAction("/api/youtube/downloads/cancel-all", {})
                                }
                                Item { Layout.fillWidth: true }
                                Label {
                                    text: "L’analyse charge le titre, la résolution maximale et les langues de sous-titres."
                                    opacity: 0.5
                                    font.pixelSize: 11
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                Label { text: "Téléchargements"; font.bold: true; font.pixelSize: 16 }
                                Item { Layout.fillWidth: true }
                                Button {
                                    text: "Vider les terminées"
                                    enabled: root.youtubeDoneJobs.length > 0
                                    onClicked: root.postAction("/api/youtube/downloads/clear-finished", {})
                                }
                            }

                            Label {
                                visible: root.youtubeActiveJobs.length > 0
                                text: "En cours"
                                font.bold: true
                                opacity: 0.75
                            }
                            Repeater {
                                model: root.youtubeActiveJobs
                                delegate: YoutubeJobCard { job: modelData }
                            }

                            Label {
                                visible: root.youtubeDoneJobs.length > 0
                                text: "Terminés"
                                font.bold: true
                                opacity: 0.75
                            }
                            Repeater {
                                model: root.youtubeDoneJobs
                                delegate: YoutubeJobCard { job: modelData }
                            }

                            Label {
                                visible: root.youtubeJobs.length === 0
                                Layout.fillWidth: true
                                Layout.topMargin: 20
                                horizontalAlignment: Text.AlignHCenter
                                text: "Aucun téléchargement pour le moment."
                                opacity: 0.6
                            }
                        }
                    }
                }
            }

            Item {
                id: musicPage
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 24
                    spacing: 12

                    Label { text: "Musique"; font.pixelSize: 24; font.bold: true }
                    Label {
                        text: "YouTube Music, SoundCloud et Bandcamp : analyse l’album ou la playlist, choisis les pistes, puis télécharge."
                        opacity: 0.7
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                    }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        text: root.tools.ytdlp ? "yt-dlp : " + (root.tools.ytdlp_version || "installé") : "yt-dlp : introuvable"
                        font.pixelSize: 12
                        color: root.tools.ytdlp ? palette.text : "tomato"
                    }

                    ScrollView {
                        id: musicScroll
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true

                        ColumnLayout {
                            width: musicScroll.width - 14
                            spacing: 12

                            Card {
                                Layout.fillWidth: true
                                title: "Source"

                                TextField {
                                    id: musicUrlField
                                    Layout.fillWidth: true
                                    placeholderText: "Lien YouTube Music, SoundCloud ou Bandcamp…"
                                    selectByMouse: true
                                }
                                GridLayout {
                                    Layout.fillWidth: true
                                    columns: 2
                                    columnSpacing: 12

                                    Label { text: "Cookies navigateur"; Layout.preferredWidth: 140 }
                                    ComboBox {
                                        id: musicCookieCombo
                                        Layout.fillWidth: true
                                        textRole: "label"
                                        valueRole: "value"
                                        model: root.cookieBrowserOptions
                                        currentIndex: 0
                                    }
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 10
                                    Button {
                                        text: root.analysisBusy ? "Analyse en cours…" : "Analyser"
                                        enabled: !root.analysisBusy && musicUrlField.text.trim().length > 0 && root.tools.ytdlp !== null
                                        onClicked: root.analyzeMusic()
                                    }
                                    Label {
                                        visible: root.analysisBusy
                                        text: "yt-dlp récupère les métadonnées et les pistes…"
                                        opacity: 0.6
                                    }
                                }
                            }

                            Card {
                                Layout.fillWidth: true
                                visible: root.musicAlbum !== null
                                title: root.musicAlbum ? "Analyse — " + root.musicAlbum.title : "Analyse"

                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    visible: root.musicAlbum !== null && (root.musicAlbum.artist.length > 0 || root.musicAlbum.year.length > 0)
                                    text: root.musicAlbum
                                          ? [root.musicAlbum.artist, root.musicAlbum.year].filter(function(value) { return value && value.length > 0; }).join(" — ")
                                          : ""
                                    opacity: 0.75
                                }
                                Label {
                                    Layout.fillWidth: true
                                    visible: root.musicAlbum !== null
                                    text: root.musicAlbum ? root.musicAlbum.tracks.length + " piste(s) — " + root.selectedTrackIndexes.length + " sélectionnée(s)" : ""
                                    font.bold: true
                                    opacity: 0.8
                                }

                                Repeater {
                                    model: root.musicAlbum ? root.musicAlbum.tracks : []
                                    delegate: CheckBox {
                                        Layout.fillWidth: true
                                        text: modelData.title + (modelData.artist && modelData.artist.length > 0 ? "  —  " + modelData.artist : "")
                                        checked: root.isTrackSelected(modelData.index)
                                        onToggled: root.toggleTrack(modelData.index, checked)
                                    }
                                }
                            }

                            Card {
                                Layout.fillWidth: true
                                title: "Téléchargement"

                                GridLayout {
                                    Layout.fillWidth: true
                                    columns: 2
                                    columnSpacing: 12
                                    rowSpacing: 10

                                    Label { text: "Format"; Layout.preferredWidth: 140 }
                                    ComboBox {
                                        id: musicFormatCombo
                                        Layout.fillWidth: true
                                        textRole: "label"
                                        valueRole: "value"
                                        currentIndex: 0
                                        model: [
                                            { "label": "Original — sans conversion", "value": "original" },
                                            { "label": "MP3", "value": "mp3" },
                                            { "label": "AAC", "value": "aac" },
                                            { "label": "M4A", "value": "m4a" },
                                            { "label": "Opus", "value": "opus" },
                                            { "label": "Vorbis (OGG)", "value": "vorbis" },
                                            { "label": "FLAC", "value": "flac" }
                                        ]
                                    }
                                    Label { text: "Qualité audio" }
                                    TextField {
                                        id: musicQualityField
                                        Layout.fillWidth: true
                                        text: "0"
                                        placeholderText: "0 (meilleur VBR) ou 192K"
                                    }
                                    Label { text: "Dossier de destination" }
                                    TextField {
                                        id: musicFolderField
                                        Layout.fillWidth: true
                                        placeholderText: "Dossier courant si vide"
                                    }
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 20
                                    CheckBox {
                                        id: musicEmbedMetadata
                                        text: "Intégrer les métadonnées"
                                        checked: true
                                    }
                                    CheckBox {
                                        id: musicEmbedThumbnail
                                        text: "Intégrer la pochette"
                                        checked: true
                                    }
                                }

                                Label {
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    opacity: 0.62
                                    text: "Les fichiers sont rangés dans « Artiste / Album / ». Un seul album est traité à la fois, piste par piste."
                                }

                                Button {
                                    text: "Télécharger la sélection"
                                    highlighted: true
                                    enabled: root.musicAlbum !== null && root.selectedTrackIndexes.length > 0 && root.tools.ytdlp !== null
                                    onClicked: root.startMusicDownload()
                                }
                            }

                            Label {
                                Layout.fillWidth: true
                                visible: root.musicError.length > 0
                                text: root.musicError
                                color: "tomato"
                                wrapMode: Text.Wrap
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                Label { text: "Téléchargements"; font.bold: true; font.pixelSize: 16 }
                                Item { Layout.fillWidth: true }
                                Button {
                                    text: "Vider les terminés"
                                    enabled: root.musicDoneJobs.length > 0
                                    onClicked: root.postAction("/api/music/downloads/clear-finished", {})
                                }
                            }

                            Label {
                                visible: root.musicActiveJobs.length > 0
                                text: "En cours"
                                font.bold: true
                                opacity: 0.75
                            }
                            Repeater {
                                model: root.musicActiveJobs
                                delegate: MusicJobCard { job: modelData }
                            }

                            Label {
                                visible: root.musicDoneJobs.length > 0
                                text: "Terminés"
                                font.bold: true
                                opacity: 0.75
                            }
                            Repeater {
                                model: root.musicDoneJobs
                                delegate: MusicJobCard { job: modelData }
                            }

                            Label {
                                visible: root.musicJobs.length === 0
                                Layout.fillWidth: true
                                Layout.topMargin: 20
                                horizontalAlignment: Text.AlignHCenter
                                text: "Aucun téléchargement musical pour le moment."
                                opacity: 0.6
                            }
                        }
                    }
                }
            }

            Item {
                id: playlistsPage
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 24
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: "Listes locales"; font.pixelSize: 24; font.bold: true }
                        Item { Layout.fillWidth: true }
                        Button {
                            text: "Actualiser"
                            enabled: !root.playlistLoading
                            onClicked: root.loadPlaylists()
                        }
                        Button {
                            text: "Ouvrir le dossier"
                            enabled: root.playlistDirectory.length > 0
                            onClicked: Qt.openUrlExternally(root.toFileUrl(root.playlistDirectory))
                        }
                    }
                    Label {
                        text: "Fichiers .m3u, .m3u8 et .xspf détectés à côté de l’application, ou dans le dossier indiqué par KAGESTREAM_PLAYLIST_DIR."
                        opacity: 0.7
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                    }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        font.pixelSize: 12
                        text: "Dossier : " + (root.playlistDirectory || "—")
                        opacity: 0.7
                    }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        text: root.playlistFiles.length + " liste(s) — " + root.playlistEntries.length + " lien(s)"
                        font.bold: true
                        opacity: 0.8
                    }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        visible: root.playlistError.length > 0
                        text: root.playlistError
                        color: "tomato"
                    }

                    TextField {
                        id: playlistSearchField
                        Layout.fillWidth: true
                        placeholderText: "Rechercher une chaîne, un groupe, une liste ou une URL…"
                        text: root.playlistSearch
                        onTextChanged: {
                            root.playlistSearch = text;
                            root.playlistSelected = null;
                            playlistList.currentIndex = -1;
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        radius: 8
                        color: palette.base
                        border.color: palette.mid
                        border.width: 1

                        ListView {
                            id: playlistList
                            anchors.fill: parent
                            anchors.margins: 6
                            clip: true
                            spacing: 2
                            model: root.filteredPlaylistEntries
                            currentIndex: -1
                            delegate: ItemDelegate {
                                width: playlistList.width
                                highlighted: ListView.isCurrentItem
                                onClicked: {
                                    playlistList.currentIndex = index;
                                    root.playlistSelected = modelData;
                                }
                                contentItem: ColumnLayout {
                                    spacing: 2
                                    Label {
                                        Layout.fillWidth: true
                                        text: modelData.title
                                        font.bold: true
                                        elide: Text.ElideRight
                                    }
                                    Label {
                                        Layout.fillWidth: true
                                        visible: modelData.group.length > 0
                                        text: modelData.group
                                        opacity: 0.65
                                        font.pixelSize: 12
                                        elide: Text.ElideRight
                                    }
                                    Label {
                                        Layout.fillWidth: true
                                        text: modelData.source + "  —  " + modelData.url
                                        opacity: 0.55
                                        font.pixelSize: 11
                                        elide: Text.ElideMiddle
                                    }
                                }
                            }
                        }

                        Label {
                            anchors.centerIn: parent
                            visible: !root.playlistLoading && root.filteredPlaylistEntries.length === 0
                            text: root.playlistEntries.length === 0
                                  ? "Aucun lien de liste locale détecté."
                                  : "Aucun résultat pour cette recherche."
                            opacity: 0.6
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10
                        Label {
                            Layout.fillWidth: true
                            text: root.playlistSelected
                                  ? root.playlistSelected.title + " — " + root.playlistSelected.url
                                  : "Sélectionne une chaîne dans la liste."
                            elide: Text.ElideMiddle
                            opacity: 0.8
                            wrapMode: Text.Wrap
                        }
                        Button {
                            text: "Utiliser dans Capturer"
                            enabled: root.playlistSelected !== null
                            onClicked: root.usePlaylistEntry(root.playlistSelected, false)
                        }
                        Button {
                            text: "Enregistrer maintenant"
                            highlighted: true
                            enabled: root.playlistSelected !== null && root.tools.ffmpeg !== null && (root.tools.streamlink !== null || root.tools.ffmpeg !== null)
                            onClicked: root.usePlaylistEntry(root.playlistSelected, true)
                        }
                    }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        opacity: 0.55
                        font.pixelSize: 12
                        text: "Pour programmer une chaîne, utilise « Utiliser dans Capturer » puis renseigne les heures dans la section Programmation."
                    }
                }
            }

            Item {
                id: logsPage
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 24
                    spacing: 12

                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: "Journal"; font.pixelSize: 24; font.bold: true }
                        Item { Layout.fillWidth: true }
                        Button {
                            text: "Vider l’affichage"
                            onClicked: root.logText = ""
                        }
                    }
                    Label {
                        text: "Journal technique des captures, des en-têtes masqués et des commandes Streamlink / FFmpeg."
                        opacity: 0.7
                    }

                    ScrollView {
                        id: logScroll
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        TextArea {
                            id: logArea
                            readOnly: true
                            text: root.logText
                            wrapMode: TextEdit.Wrap
                            font.family: "monospace"
                            font.pixelSize: 12
                            width: logScroll.width - 14
                            selectByMouse: true
                            onTextChanged: if (root.page === "logs") cursorPosition = length
                        }
                    }
                }
            }

            Item {
                id: toolsPage
                ScrollView {
                    id: toolsScroll
                    anchors.fill: parent
                    anchors.margins: 24
                    clip: true
                    ColumnLayout {
                        width: toolsScroll.width - 14
                        spacing: 14

                    Label { text: "Outils"; font.pixelSize: 24; font.bold: true }
                    Label {
                        text: "Détection des moteurs disponibles sur cette machine."
                        opacity: 0.7
                    }

                    Card {
                        Layout.fillWidth: true
                        title: "Moteurs détectés"

                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: "Streamlink : " + (root.tools.streamlink || "introuvable")
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: "Version Streamlink : " + (root.tools.streamlink_version || "inconnue")
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: "FFmpeg : " + (root.tools.ffmpeg || "introuvable")
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: "FFprobe : " + (root.tools.ffprobe || "introuvable")
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: "yt-dlp : " + (root.tools.ytdlp || "introuvable")
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: "Version yt-dlp : " + (root.tools.ytdlp_version || "inconnue")
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: "Runtime JavaScript : "
                                  + (root.tools.javascript_runtime_name
                                     ? root.tools.javascript_runtime_name + " — " + root.tools.javascript_runtime_path
                                     : "introuvable")
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: "aria2c : " + (root.tools.aria2c || "introuvable")
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: "Navigateurs pour cookies : "
                                  + ((root.tools.browsers && root.tools.browsers.length > 0)
                                     ? root.tools.browsers.join(", ")
                                     : "aucun détecté")
                        }
                        Flow {
                            Layout.fillWidth: true
                            spacing: 8
                            Button {
                                text: "Actualiser"
                                onClicked: root.postAction("/api/tools/refresh", {})
                            }
                            Button {
                                text: root.installingYtdlp ? "Installation de yt-dlp…" : "Installer / mettre à jour yt-dlp"
                                enabled: !root.installingAnyDependency
                                onClicked: root.installDependency("ytdlp")
                            }
                            Button {
                                text: root.installingDeno ? "Installation de Deno…" : "Installer / mettre à jour Deno"
                                enabled: !root.installingAnyDependency
                                onClicked: root.installDependency("deno")
                            }
                            Button {
                                text: root.installingFfmpeg ? "Installation de FFmpeg…" : "Installer / mettre à jour FFmpeg"
                                enabled: !root.installingAnyDependency
                                onClicked: root.installDependency("ffmpeg")
                            }
                            Button {
                                text: root.installingStreamlink ? "Installation de Streamlink…" : "Installer / mettre à jour Streamlink"
                                enabled: !root.installingAnyDependency
                                onClicked: root.installDependency("streamlink")
                            }
                            Button {
                                text: root.installingAria2 ? "Installation d’aria2…" : "Installer / mettre à jour aria2"
                                enabled: !root.installingAnyDependency
                                onClicked: root.installDependency("aria2")
                            }
                        }
                        Label {
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            visible: root.depMessage.length > 0
                            text: root.depMessage
                            color: "mediumseagreen"
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        opacity: 0.6
                        text: "Déjà utilisables : capture, aperçu en direct, en-têtes HTTP, téléchargements YouTube et musicaux, listes locales, analyse des liens yt-dlp. L’installation de yt-dlp, Deno, FFmpeg/FFprobe, Streamlink et aria2 est disponible ici. Sur Linux, aria2 passe par le gestionnaire de paquets du système ; sur macOS, par Homebrew ; sur Windows, par l’archive officielle."
                    }
                }
                }
            }
        }
    }

    Dialog {
        id: startupDialog
        modal: true
        title: "Dépendances manquantes"
        width: 580
        closePolicy: Popup.NoAutoClose

        contentItem: ColumnLayout {
            spacing: 12

            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: "KageStream a détecté que certains outils ne sont pas installés sur cette machine. Ils sont nécessaires pour capturer, télécharger ou accélérer les téléchargements."
            }
            Repeater {
                model: root.startupMissing
                delegate: Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: 38
                    radius: 7
                    color: palette.alternateBase
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        Label {
                            Layout.fillWidth: true
                            text: modelData.label
                            elide: Text.ElideRight
                        }
                    }
                }
            }
            Label {
                Layout.fillWidth: true
                visible: root.startupInstalling
                wrapMode: Text.Wrap
                opacity: 0.8
                text: "Installation en cours : " + root.startupCurrentLabel
            }
            Label {
                Layout.fillWidth: true
                visible: root.startupError.length > 0
                wrapMode: Text.Wrap
                color: "tomato"
                text: root.startupError
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                opacity: 0.55
                font.pixelSize: 12
                text: "Sous Linux, l’installation d’aria2 peut demander une autorisation administrateur. Les autres outils sont installés dans le dossier utilisateur de KageStream."
            }
        }

        footer: Item {
            implicitHeight: 52
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                anchors.bottomMargin: 10
                spacing: 8
                Item { Layout.fillWidth: true }
                Button {
                    text: "Plus tard"
                    enabled: !root.startupInstalling
                    onClicked: startupDialog.close()
                }
                Button {
                    text: "Ouvrir Outils"
                    enabled: !root.startupInstalling
                    onClicked: {
                        startupDialog.close();
                        root.page = "tools";
                        root.postAction("/api/tools/refresh", {});
                    }
                }
                Button {
                    text: root.startupInstalling ? "Installation…" : "Installer les manquants"
                    highlighted: true
                    enabled: !root.startupInstalling && root.startupMissing.length > 0
                    onClicked: root.startMissingInstall()
                }
            }
        }
    }

    Dialog {
        id: cutDialog
        modal: true
        title: "Couper cette vidéo"
        width: 480
        property string jobId: ""
        property string errorText: ""
        property string durationText: "Durée totale : calcul en cours…"

        contentItem: ColumnLayout {
            spacing: 10

            Label {
                Layout.fillWidth: true
                text: cutDialog.durationText
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                opacity: 0.65
                text: "Les bornes acceptent HH:MM:SS, MM:SS ou un nombre de secondes. Le fichier original n’est jamais modifié."
            }
            GridLayout {
                Layout.fillWidth: true
                columns: 2
                columnSpacing: 10
                rowSpacing: 8

                Label { text: "Début" }
                TextField {
                    id: cutStartField
                    Layout.fillWidth: true
                    placeholderText: "HH:MM:SS, MM:SS ou secondes"
                }
                Label { text: "Fin" }
                TextField {
                    id: cutEndField
                    Layout.fillWidth: true
                    placeholderText: "HH:MM:SS, MM:SS ou secondes"
                }
            }
            Label {
                Layout.fillWidth: true
                visible: cutDialog.errorText.length > 0
                text: cutDialog.errorText
                color: "tomato"
                wrapMode: Text.Wrap
            }
        }

        footer: Item {
            implicitHeight: 52
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                anchors.bottomMargin: 10
                spacing: 8
                Item { Layout.fillWidth: true }
                Button {
                    text: "Annuler"
                    onClicked: cutDialog.close()
                }
                Button {
                    text: "Couper"
                    highlighted: true
                    onClicked: root.submitCut()
                }
            }
        }
    }

    Window {
        id: previewWindow
        width: 1000
        height: 640
        minimumWidth: 640
        minimumHeight: 400
        visible: false
        title: "Aperçu — " + root.previewJobLabel
        color: "black"
        flags: Qt.Window

        MediaPlayer {
            id: previewPlayer
            audioOutput: AudioOutput { volume: 0.8 }
            videoOutput: previewVideoOutput
            onMediaStatusChanged: {
                if (previewWindow.visible && (mediaStatus === MediaPlayer.EndOfMedia || mediaStatus === MediaPlayer.InvalidMedia)) {
                    previewReloadTimer.restart();
                }
            }
            onErrorOccurred: function(error, errorString) {
                if (previewWindow.visible) {
                    previewReloadTimer.restart();
                }
            }
        }

        VideoOutput {
            id: previewVideoOutput
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: previewBar.top
        }

        Rectangle {
            id: previewBar
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: 54
            color: "#cc000000"

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 10
                spacing: 10

                Label {
                    text: root.previewJobLabel
                    color: "white"
                    font.bold: true
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                Label {
                    text: root.previewFollowsLive() ? "En direct" : "Fichier"
                    color: root.previewFollowsLive() ? "#7ee787" : "#cccccc"
                }
                Button {
                    text: "Revenir au direct"
                    onClicked: root.reloadPreview()
                }
                Button {
                    text: "Fermer"
                    onClicked: {
                        previewPlayer.stop();
                        previewPlayer.source = "";
                        previewWindow.visible = false;
                    }
                }
            }
        }

        Timer {
            id: previewReloadTimer
            interval: 1200
            repeat: false
            onTriggered: {
                if (previewWindow.visible && root.previewFollowsLive()) {
                    root.reloadPreview();
                }
            }
        }
    }
}
