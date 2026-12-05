//! Format pairing and the `_original_track` graft, ported from the
//! Kotlin `VideoAudioMuxPairing.kt` and `OriginalTrackGraft.kt`
//! (Wave K4e, EXTRACTOR-RE.md §4.4 / §8.2).
//!
//! `VideoAudioMuxPairing` is a decision dispatcher only — "does this
//! format need muxing, and which audio format pairs with it?" — the
//! actual A/V muxing happens downstream (ffmpeg in the download
//! manager). As in the Kotlin file, this is a PARTIAL PORT flagged
//! honestly: the original dispatches through five adapters whose
//! identities and rules were not recovered; this implements the
//! YouTube subset only. Note the Kotlin subset's code is driven by
//! the format fields themselves (group / acodec / container /
//! abr_kbps); it does not consult `YouTubeCodecTable`, so neither
//! does this port.

use std::future::Future;
use std::pin::Pin;

use crate::audio_tracks::AudioTrackLogic;
use crate::clients::YouTubeClientConfig;
use crate::error::ExtractResult;
use crate::model::{ExtractedMediaInfo, FormatOption, MediaKind};

/// Port of the Kotlin `object VideoAudioMuxPairing`
/// (`VideoAudioMuxImpl`'s decision logic, §4.4).
pub struct VideoAudioMuxPairing;

impl VideoAudioMuxPairing {
    /// True when `format` is a video format carrying no audio of its
    /// own (blank or "none" audio codec) and therefore needs a paired
    /// audio track muxed in at download time.
    ///
    /// Note: decipher state (`requires_decipher`) does **not** affect
    /// pairing — a ciphered video-only format still needs its audio
    /// pair; deciphering decides whether the URL is usable, not
    /// whether the streams must be combined.
    pub fn is_format_need_mux(format: &FormatOption) -> bool {
        if format.group != MediaKind::Video {
            return false;
        }
        let acodec = format.acodec.trim();
        acodec.is_empty() || acodec.eq_ignore_ascii_case("none")
    }

    /// Picks the audio format to pair with `video` from
    /// `audio_formats`, cloned out of the candidate list.
    ///
    /// Candidates: native audio formats (`group == Audio`) that carry
    /// a direct `download_url`. Preference order:
    /// 1. m4a container with abr in 96..192 kbps, closest to 128 kbps;
    /// 2. otherwise the highest-abr m4a;
    /// 3. otherwise the highest-abr audio of any container;
    /// 4. `None` when there are no candidates.
    pub fn pick_audio_format(
        video: &FormatOption,
        audio_formats: &[FormatOption],
    ) -> Option<FormatOption> {
        if !Self::is_format_need_mux(video) {
            return None;
        }
        let candidates: Vec<&FormatOption> = audio_formats
            .iter()
            .filter(|format| {
                format.group == MediaKind::Audio
                    && format
                        .download_url
                        .as_deref()
                        .is_some_and(|url| !url.trim().is_empty())
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }

        let m4a: Vec<&FormatOption> = candidates
            .iter()
            .filter(|format| format.container.eq_ignore_ascii_case("m4a"))
            .copied()
            .collect();
        let in_range: Vec<&FormatOption> = m4a
            .iter()
            .filter(|format| (96..=192).contains(&format.abr_kbps))
            .copied()
            .collect();
        if !in_range.is_empty() {
            // Kotlin minByOrNull: the FIRST minimum wins ties.
            return in_range
                .into_iter()
                .reduce(|best, next| {
                    if (next.abr_kbps - 128).abs() < (best.abr_kbps - 128).abs() {
                        next
                    } else {
                        best
                    }
                })
                .cloned();
        }
        if !m4a.is_empty() {
            // Kotlin maxByOrNull: the FIRST maximum wins ties.
            return m4a
                .into_iter()
                .reduce(|best, next| {
                    if next.abr_kbps > best.abr_kbps {
                        next
                    } else {
                        best
                    }
                })
                .cloned();
        }
        candidates
            .into_iter()
            .reduce(|best, next| {
                if next.abr_kbps > best.abr_kbps {
                    next
                } else {
                    best
                }
            })
            .cloned()
    }

    /// Convenience: pair for `chosen` out of `info.all_formats`.
    pub fn pair_for(info: &ExtractedMediaInfo, chosen: &FormatOption) -> Option<FormatOption> {
        Self::pick_audio_format(chosen, &info.all_formats)
    }
}

/// Port of the Kotlin `object OriginalTrackGraft`: the
/// `_original_track` graft (`Youtube.z()` / `Youtube.g0()` /
/// `Youtube.W`, §8.2).
pub struct OriginalTrackGraft;

impl OriginalTrackGraft {
    /// The `z()` pass. `reextract` runs one candidate client and
    /// returns its media info; an `Err` is the Rust analogue of both
    /// of the Kotlin failure shapes (the reextract lambda throwing —
    /// caught per client — and it returning null): either way the
    /// pass moves to the next candidate.
    ///
    /// Semantics (from the decompiled source): the winner's audio
    /// formats are inspected; with none, the winner is returned
    /// unchanged. The track type of the FIRST audio format's
    /// downloadUrl decides: empty/null or already original ->
    /// unchanged. Otherwise each candidate client with
    /// `support_multi_audio_tracks`, in order, is re-extracted; a
    /// success with NO audio formats STOPS the pass outright; a
    /// success with audio formats grafts via
    /// [`OriginalTrackGraft::graft`] and suffixes the winner's
    /// extractorType with "_original_track".
    pub async fn apply(
        winner: ExtractedMediaInfo,
        candidates: &[YouTubeClientConfig],
        reextract: &(dyn Fn(
                YouTubeClientConfig,
            ) -> Pin<
                Box<dyn Future<Output = ExtractResult<ExtractedMediaInfo>> + Send>,
            > + Sync),
    ) -> ExtractedMediaInfo {
        let first_audio = winner
            .all_formats
            .iter()
            .find(|format| format.group == MediaKind::Audio);
        let first_audio = match first_audio {
            Some(format) => format,
            None => return winner,
        };
        let track_type = AudioTrackLogic::track_type_of(first_audio.download_url.as_deref());
        match track_type.as_deref() {
            None => return winner,
            Some("") => return winner,
            Some(track_type) if AudioTrackLogic::is_original_track_type(Some(track_type)) => {
                return winner;
            }
            _ => {}
        }
        for client in candidates {
            if !client.spec().support_multi_audio_tracks {
                continue;
            }
            let other = match reextract(*client).await {
                Ok(other) => other,
                Err(_) => continue,
            };
            if !other
                .all_formats
                .iter()
                .any(|format| format.group == MediaKind::Audio)
            {
                return winner;
            }
            let mut grafted = Self::graft(&winner, &other);
            grafted.extractor_type = format!("{}_original_track", winner.extractor_type);
            return grafted;
        }
        winner
    }

    /// Port of `g0(target, source)`: for each audio format in
    /// `target`, find the first source audio format with an equal tag
    /// ([`OriginalTrackGraft::tag_key`]) such that the source's URL
    /// track type is original, and replace the target format at its
    /// index with the source format. Pure: neither input is mutated.
    ///
    /// Desktop divergence (as documented in the Kotlin file): only
    /// `all_formats` is grafted — the original's Format list is the
    /// single format list, while the desktop's quick lists are
    /// desktop-only synthetic choices with no original counterpart.
    pub fn graft(target: &ExtractedMediaInfo, source: &ExtractedMediaInfo) -> ExtractedMediaInfo {
        let source_audios: Vec<&FormatOption> = source
            .all_formats
            .iter()
            .filter(|format| format.group == MediaKind::Audio)
            .collect();
        if source_audios.is_empty() {
            return target.clone();
        }
        let mut new_formats = target.all_formats.clone();
        for (index, format) in target.all_formats.iter().enumerate() {
            if format.group != MediaKind::Audio {
                continue;
            }
            let matched = source_audios.iter().find(|candidate| {
                Self::tag_key(candidate) == Self::tag_key(format)
                    && AudioTrackLogic::is_original_track_type(
                        AudioTrackLogic::track_type_of(candidate.download_url.as_deref())
                            .as_deref(),
                    )
            });
            if let Some(matched) = matched {
                new_formats[index] = (*matched).clone();
            }
        }
        let mut grafted = target.clone();
        grafted.all_formats = new_formats;
        grafted
    }

    /// Port of the private `W` tag key: codecStandard equality,
    /// falling back to formatId when the codecStandard is blank.
    fn tag_key(format: &FormatOption) -> &str {
        if format.codec_standard.trim().is_empty() {
            &format.format_id
        } else {
            &format.codec_standard
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{ExtractError, ExtractionException};
    use std::sync::Mutex;

    /// Mirrors the Kotlin test file's `format(...)` helper, including
    /// its `codecStandard = id if blank` default.
    fn format(
        id: &str,
        group: MediaKind,
        container: &str,
        abr_kbps: i32,
        download_url: Option<&str>,
    ) -> FormatOption {
        let mut format = FormatOption::new(id, id, group, container);
        format.abr_kbps = abr_kbps;
        format.download_url = download_url.map(str::to_string);
        format.play_url = format.download_url.clone();
        format.codec_standard = id.to_string();
        format
    }

    fn video_only(id: &str, container: &str) -> FormatOption {
        format(id, MediaKind::Video, container, 0, Some("https://example.test/v"))
    }

    fn audio(id: &str, container: &str, abr_kbps: i32) -> FormatOption {
        format(
            id,
            MediaKind::Audio,
            container,
            abr_kbps,
            Some("https://example.test/a"),
        )
    }

    // -- VideoAudioMuxPairing ------------------------------------------
    // The Kotlin test file exercises pairing through the SABR
    // paired-audio port (a different file); these cases translate the
    // documented preference order of VideoAudioMuxPairing itself.

    #[test]
    fn mux_need_requires_video_group_and_no_audio_codec() {
        let mut video = video_only("137", "mp4");
        assert!(VideoAudioMuxPairing::is_format_need_mux(&video));
        video.acodec = "none".to_string();
        assert!(VideoAudioMuxPairing::is_format_need_mux(&video));
        video.acodec = "NONE".to_string();
        assert!(VideoAudioMuxPairing::is_format_need_mux(&video));
        video.acodec = "mp4a.40.2".to_string();
        assert!(!VideoAudioMuxPairing::is_format_need_mux(&video));
        // Audio formats never need muxing, whatever their acodec.
        let audio_format = audio("140", "m4a", 128);
        assert!(!VideoAudioMuxPairing::is_format_need_mux(&audio_format));
        // Decipher state does not affect pairing.
        let mut ciphered = video_only("137", "mp4");
        ciphered.requires_decipher = true;
        assert!(VideoAudioMuxPairing::is_format_need_mux(&ciphered));
    }

    #[test]
    fn pick_audio_prefers_in_range_m4a_closest_to_128() {
        let video = video_only("137", "mp4");
        let m4a_96 = audio("139", "m4a", 96);
        let m4a_160 = audio("140", "m4a", 160);
        let webm_128 = audio("251", "webm", 128);
        // |160-128| = 32 < |96-128| = 32? No: 160 is 32 away, 96 is 32
        // away — a tie, and Kotlin minByOrNull keeps the first.
        let picked = VideoAudioMuxPairing::pick_audio_format(
            &video,
            &[m4a_96.clone(), m4a_160.clone(), webm_128.clone()],
        );
        assert_eq!(Some(m4a_96.clone()), picked);
        // A strictly closer in-range m4a wins regardless of order.
        let m4a_140 = audio("141", "m4a", 140);
        let picked = VideoAudioMuxPairing::pick_audio_format(
            &video,
            &[m4a_96.clone(), m4a_140.clone(), webm_128],
        );
        assert_eq!(Some(m4a_140), picked);
    }

    #[test]
    fn pick_audio_falls_back_to_highest_m4a_then_highest_any() {
        let video = video_only("137", "mp4");
        // No in-range m4a -> highest-abr m4a (even over a higher webm).
        let m4a_256 = audio("141", "m4a", 256);
        let m4a_48 = audio("139", "m4a", 48);
        let webm_320 = audio("251", "webm", 320);
        let picked = VideoAudioMuxPairing::pick_audio_format(
            &video,
            &[m4a_48, m4a_256.clone(), webm_320.clone()],
        );
        assert_eq!(Some(m4a_256), picked);
        // No m4a at all -> highest-abr audio of any container.
        let webm_50 = audio("249", "webm", 50);
        let picked =
            VideoAudioMuxPairing::pick_audio_format(&video, &[webm_50, webm_320.clone()]);
        assert_eq!(Some(webm_320), picked);
    }

    #[test]
    fn pick_audio_requires_candidates_and_mux_need() {
        let video = video_only("137", "mp4");
        // No audio formats at all.
        assert_eq!(None, VideoAudioMuxPairing::pick_audio_format(&video, &[]));
        // Audio without a download URL is not a candidate.
        let mut no_url = audio("140", "m4a", 128);
        no_url.download_url = None;
        assert_eq!(
            None,
            VideoAudioMuxPairing::pick_audio_format(&video, &[no_url])
        );
        let mut blank_url = audio("140", "m4a", 128);
        blank_url.download_url = Some("  ".to_string());
        assert_eq!(
            None,
            VideoAudioMuxPairing::pick_audio_format(&video, &[blank_url])
        );
        // A video that carries its own audio needs no pair.
        let mut muxed = video_only("18", "mp4");
        muxed.acodec = "mp4a.40.2".to_string();
        assert_eq!(
            None,
            VideoAudioMuxPairing::pick_audio_format(&muxed, &[audio("140", "m4a", 128)])
        );
    }

    #[test]
    fn pair_for_uses_all_formats() {
        let video = video_only("137", "mp4");
        let m4a = audio("140", "m4a", 128);
        let mut info = ExtractedMediaInfo::new("https://example.test/watch", "T");
        info.all_formats = vec![video.clone(), m4a.clone()];
        assert_eq!(Some(m4a), VideoAudioMuxPairing::pair_for(&info, &video));
    }

    // -- OriginalTrackGraft (Kotlin graft tests, fake re-extract) ------

    fn info_with(extractor_type: &str, formats: Vec<FormatOption>) -> ExtractedMediaInfo {
        let mut info = ExtractedMediaInfo::new(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "T",
        );
        info.extractor_type = extractor_type.to_string();
        info.all_formats = formats;
        info
    }

    fn graft_video() -> FormatOption {
        format("137", MediaKind::Video, "mp4", 0, None)
    }

    fn dubbed_audio() -> FormatOption {
        format(
            "140",
            MediaKind::Audio,
            "m4a",
            0,
            Some("https://example.test/a140?xtags=acont=dubbed:lang=hi"),
        )
    }

    fn original_audio() -> FormatOption {
        format(
            "140",
            MediaKind::Audio,
            "m4a",
            0,
            Some("https://example.test/a140?xtags=acont=original:lang=hi"),
        )
    }

    fn multi_clients() -> Vec<YouTubeClientConfig> {
        vec![
            YouTubeClientConfig::Mweb,        // supportMultiAudioTracks = false
            YouTubeClientConfig::WebEmbedded, // true
            YouTubeClientConfig::TvApi,       // true
        ]
    }

    type Reextract<'a> = dyn Fn(
            YouTubeClientConfig,
        ) -> Pin<Box<dyn Future<Output = ExtractResult<ExtractedMediaInfo>> + Send>>
        + Sync
        + 'a;

    #[tokio::test]
    async fn graft_skips_when_already_original() {
        let calls = Mutex::new(Vec::new());
        let winner = info_with("yt", vec![graft_video(), original_audio()]);
        let reextract: &Reextract = &|client| {
            calls.lock().unwrap().push(client);
            let source = info_with("src", vec![graft_video(), original_audio()]);
            Box::pin(async move { Ok(source) })
        };
        let result =
            OriginalTrackGraft::apply(winner.clone(), &multi_clients(), reextract).await;
        assert!(calls.lock().unwrap().is_empty());
        assert_eq!(winner, result);
        // No audio formats at all -> also unchanged, no calls.
        let no_audio = info_with("yt", vec![graft_video()]);
        let result =
            OriginalTrackGraft::apply(no_audio.clone(), &multi_clients(), reextract).await;
        assert_eq!(no_audio, result);
        assert!(calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn graft_replaces_audio_and_suffixes_extractor_type() {
        let calls = Mutex::new(Vec::new());
        let winner = info_with("yt", vec![graft_video(), dubbed_audio()]);
        let reextract: &Reextract = &|client| {
            calls.lock().unwrap().push(client);
            let source = info_with("src", vec![graft_video(), original_audio()]);
            Box::pin(async move { Ok(source) })
        };
        let result = OriginalTrackGraft::apply(winner, &multi_clients(), reextract).await;
        // The non-multi client is never re-extracted.
        assert_eq!(
            vec![YouTubeClientConfig::WebEmbedded],
            *calls.lock().unwrap()
        );
        assert_eq!("yt_original_track", result.extractor_type);
        assert_eq!(
            original_audio().download_url,
            result
                .all_formats
                .iter()
                .find(|format| format.group == MediaKind::Audio)
                .unwrap()
                .download_url
        );
        // The video format is untouched.
        assert_eq!(
            graft_video(),
            *result
                .all_formats
                .iter()
                .find(|format| format.group == MediaKind::Video)
                .unwrap()
        );
    }

    #[tokio::test]
    async fn graft_stops_when_source_has_no_audio() {
        let calls = Mutex::new(Vec::new());
        let winner = info_with("yt", vec![graft_video(), dubbed_audio()]);
        let reextract: &Reextract = &|client| {
            calls.lock().unwrap().push(client);
            let source = info_with("src", vec![graft_video()]);
            Box::pin(async move { Ok(source) })
        };
        let result =
            OriginalTrackGraft::apply(winner.clone(), &multi_clients(), reextract).await;
        // z() returns outright: the second multi client is NOT tried.
        assert_eq!(
            vec![YouTubeClientConfig::WebEmbedded],
            *calls.lock().unwrap()
        );
        assert_eq!(winner, result);
    }

    #[tokio::test]
    async fn graft_falls_through_when_first_client_fails() {
        let calls = Mutex::new(Vec::new());
        let winner = info_with("yt", vec![graft_video(), dubbed_audio()]);
        let reextract: &Reextract = &|client| {
            calls.lock().unwrap().push(client);
            Box::pin(async move {
                if client == YouTubeClientConfig::WebEmbedded {
                    Err(ExtractionException::new(
                        ExtractError::Other,
                        0,
                        "boom",
                    ))
                } else {
                    Ok(info_with("src", vec![graft_video(), original_audio()]))
                }
            })
        };
        let result = OriginalTrackGraft::apply(winner, &multi_clients(), reextract).await;
        assert_eq!(
            vec![YouTubeClientConfig::WebEmbedded, YouTubeClientConfig::TvApi],
            *calls.lock().unwrap()
        );
        assert_eq!("yt_original_track", result.extractor_type);
    }

    #[test]
    fn graft_only_replaces_matching_original_tags() {
        // Source audio with a DIFFERENT tag, or a matching tag whose
        // URL is not original, must not be grafted.
        let target = info_with("yt", vec![graft_video(), dubbed_audio()]);
        let other_tag_original = format(
            "251",
            MediaKind::Audio,
            "webm",
            0,
            Some("https://example.test/a251?xtags=acont=original:lang=hi"),
        );
        let source = info_with(
            "src",
            vec![graft_video(), other_tag_original, dubbed_audio()],
        );
        let result = OriginalTrackGraft::graft(&target, &source);
        assert_eq!(
            dubbed_audio().download_url,
            result
                .all_formats
                .iter()
                .find(|format| format.group == MediaKind::Audio)
                .unwrap()
                .download_url
        );
        // A matching original IS grafted, by the pure graft() alone.
        let source = info_with("src", vec![graft_video(), original_audio()]);
        let result = OriginalTrackGraft::graft(&target, &source);
        assert_eq!(
            original_audio().download_url,
            result
                .all_formats
                .iter()
                .find(|format| format.group == MediaKind::Audio)
                .unwrap()
                .download_url
        );
        // No source audio -> target returned unchanged.
        let source = info_with("src", vec![graft_video()]);
        assert_eq!(target, OriginalTrackGraft::graft(&target, &source));
    }

    #[tokio::test]
    async fn graft_apply_still_suffixes_when_graft_replaces_nothing() {
        // z() suffixes the extractor type whenever g0 ran (a source
        // with audio was found), even if it replaced nothing.
        let winner = info_with("yt", vec![graft_video(), dubbed_audio()]);
        let other_tag_original = format(
            "251",
            MediaKind::Audio,
            "webm",
            0,
            Some("https://example.test/a251?xtags=acont=original:lang=hi"),
        );
        let source = info_with(
            "src",
            vec![graft_video(), other_tag_original, dubbed_audio()],
        );
        let reextract: &Reextract = &|_client| {
            let source = source.clone();
            Box::pin(async move { Ok(source) })
        };
        let result = OriginalTrackGraft::apply(winner, &multi_clients(), reextract).await;
        assert_eq!("yt_original_track", result.extractor_type);
        assert_eq!(
            dubbed_audio().download_url,
            result
                .all_formats
                .iter()
                .find(|format| format.group == MediaKind::Audio)
                .unwrap()
                .download_url
        );
    }
}
