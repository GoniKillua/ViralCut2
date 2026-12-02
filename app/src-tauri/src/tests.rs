use super::*;

#[test]
fn vertical_graph_uses_bottom_half_and_banner() {
    let graph = filter_graph(Format::Vertical, true, Some((400, 80)), 50.0, 86.0);
    assert_eq!(graph.matches("scale=1080:960").count(), 2);
    assert!(graph.contains("scale=1080:960"));
    assert!(graph.contains("vstack=inputs=2"));
    assert!(graph.contains("scale=864:172"));
    assert!(graph.contains("format=yuv420p"));
}

#[test]
fn square_graph_uses_pip_corner() {
    let graph = filter_graph(Format::Square, true, None, 50.0, 86.0);
    assert!(graph.contains("scale=1080:1080"));
    assert!(graph.contains("scale=360:360"));
    assert!(graph.contains("overlay=672:672"));
}

#[test]
fn wide_graph_uses_pip_corner() {
    let graph = filter_graph(Format::Wide, true, None, 50.0, 86.0);
    assert!(graph.contains("scale=1920:1080"));
    assert!(graph.contains("scale=480:270"));
    assert!(graph.contains("overlay=1392:762"));
}

#[test]
fn sanitizer_keeps_readable_name() {
    assert_eq!(sanitize_file_name("Мой проект / 1"), "Мой_проект_1");
    assert_eq!(sanitize_file_name(""), "clip");
}

#[test]
fn clock_formats_hours() {
    assert_eq!(clock_file(3725.0), "01-02-05");
}

#[test]
fn clip_bounds_never_panic_near_the_end() {
    let (start, end, len) = clip_bounds(9.99, 10.0, 10.0).expect("границы должны сжиматься");
    assert!((start - 9.8).abs() < 0.001);
    assert!((end - 10.0).abs() < 0.001);
    assert!((len - 0.2).abs() < 0.001);

    assert!(clip_bounds(0.0, 1.0, 0.1).is_err(), "слишком короткое видео");
    assert!(clip_bounds(f64::NAN, 1.0, 10.0).is_err());

    let (start, end, len) = clip_bounds(-5.0, 1.0, 10.0).expect("отрицательный старт");
    assert_eq!(start, 0.0);
    assert_eq!(end, 1.0);
    assert_eq!(len, 1.0);
}

#[test]
fn default_folder_prefers_movies_but_falls_back() {
    let folder = default_project_dir("Мой проект").expect("папка должна вычисляться");
    assert!(folder.ends_with("ViralCut2/Мой_проект"), "{folder:?}");
    assert!(
        folder.to_string_lossy().contains("Movies")
            || folder.to_string_lossy().contains("Downloads")
            || folder.starts_with(std::env::temp_dir()),
        "{folder:?}"
    );
}

#[test]
fn writable_probe_detects_permissions() {
    let dir = std::env::temp_dir().join("vc-writable-test");
    assert!(crate::ytdlp::ensure_writable(dir.clone()).is_some());
    assert!(!dir.join(".vc-write-test").exists());
}

#[test]
fn build_args_normalizes_loudness_and_skips_audio_when_absent() {
    let media = MediaInfo {
        path: "/tmp/vc-source.mp4".into(),
        duration: 60.0,
        width: 1920,
        height: 1080,
        fps: 30.0,
        has_audio: true,
        size_bytes: 1,
        video_codec: "h264".into(),
        audio_codec: Some("aac".into()),
        pix_fmt: Some("yuv420p".into()),
    };
    let args = build_args(
        Path::new("/tmp/vc-source.mp4"),
        &media,
        Format::Vertical,
        0.0,
        10.0,
        None,
        "",
        None,
        None,
        50.0,
        86.0,
        40.0,
        50.0,
        None,
        None,
        "libx264",
        Path::new("/tmp/vc-out.mp4"),
    );
    let joined = args.join(" ");
    assert!(joined.contains(LOUDNORM), "в экспорте должна быть нормализация: {joined}");
    assert!(joined.contains("-c:a aac"));
    assert!(joined.contains("-c:v libx264"));
    assert!(!joined.contains(" -an "));

    let silent = MediaInfo { has_audio: false, audio_codec: None, ..media.clone() };
    let args = build_args(
        Path::new("/tmp/vc-source.mp4"),
        &silent,
        Format::Vertical,
        0.0,
        10.0,
        None,
        "",
        None,
        None,
        50.0,
        86.0,
        40.0,
        50.0,
        None,
        None,
        "libx264",
        Path::new("/tmp/vc-out.mp4"),
    );
    let joined = args.join(" ");
    assert!(!joined.contains("loudnorm"), "у файла без звука фильтра нет: {joined}");
    assert!(joined.contains("-an"));
}

#[test]
fn subtitle_burn_is_last_filter_layer() {
    let filter = crate::subs::burn_filter(Path::new("/tmp/vc-clip.ass"));
    let graph = filter_graph_with(Format::Vertical, false, None, 50.0, 86.0, Some(&filter));
    assert!(graph.contains("subtitles=filename=/tmp/vc-clip.ass"));
    let subs_at = graph.find("subtitles=").expect("фильтр субтитров в графе");
    let format_at = graph.rfind("format=yuv420p").expect("финальный формат");
    assert!(subs_at < format_at, "субтитры должны идти до yuv420p");
    assert!(graph.ends_with("[v]"));
}

#[test]
fn exports_clip_with_burned_subtitles() {
    let _guard = crate::ffmpeg::TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Ok(tc) = Toolchain::discover() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("viralcut2-test-subs-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("временная папка");
    let source = dir.join("source.mp4");
    let second = dir.join("second.mp4");
    for (path, color) in [(&source, "red"), (&second, "blue")] {
        let status = std::process::Command::new(&tc.ffmpeg)
            .args([
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                &format!("color={color}:s=128x96:d=1"),
                "-c:v",
                "libx264",
            ])
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success());
    }
    let srt = dir.join("clip.srt");
    fs::write(&srt, "1\n00:00:00,200 --> 00:00:02,000\n Тест\n").expect("srt");

    let options = ExportOptions {
        input: source.to_string_lossy().into_owned(),
        project: "test-subs".to_string(),
        format: "9:16".to_string(),
        moments: vec![Moment {
            id: 0,
            start: 0.0,
            end: 1.0,
            duration: 1.0,
            score: 90,
            loudness: -20.0,
            speech_ratio: 1.0,
            basis: "motion".to_string(),
            hook: None,
            reason: None,
        }],
        second_video: Some(second.to_string_lossy().into_owned()),
        composition: "dual".to_string(),
        clip_subs: [(
            0,
            SubtitleStyle {
                x_percent: 75.0,
                y_percent: 90.0,
                ..Default::default()
            },
        )]
        .into(),
        banner: None,
        banner_x: 50.0,
        banner_y: 86.0,
        banner_scale: 40.0,
        output_dir: Some(dir.to_string_lossy().into_owned()),
        subs: SubtitleOptions {
            enabled: true,
            srt: Some(srt.to_string_lossy().into_owned()),
            ..SubtitleOptions::default()
        },
        resource_percent: Some(50),
        encoder: Some("libx264".to_string()),
        crop_track: false,
        crop_x: 50.0,
        crop_y: 50.0,
        crop_zoom: 100.0,
        crop_smooth: 70.0,
        crop_dead_zone: 8.0,
        second_random_offset: false,
        hook_enabled: false,
        hook_duration: 3.0,
        hook_y: 18.0,
        speed: 1.0,
        music_path: None,
        music_volume: 22.0,
        music_ducking: true,
        trim_silence: false,
        named_files: false,
        generate_covers: false,
    };

    let result = export(&tc, &options, &mut |_| {}).expect("экспорт с субтитрами");
    assert_eq!(result.files.len(), 1);
    assert_eq!(result.subtitled_clips, 1);
    assert_eq!(result.srt_path.as_deref(), Some(srt.to_string_lossy().as_ref()));
    let file = &result.files[0];
    let sample = std::process::Command::new(&tc.ffmpeg)
        .args([
            "-loglevel",
            "error",
            "-ss",
            "0.5",
            "-i",
            &file.path,
            "-frames:v",
            "1",
            "-vf",
            "scale=108:192",
            "-pix_fmt",
            "rgb24",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .output()
        .unwrap();
    assert!(sample.status.success());
    let frame = sample.stdout;
    assert_eq!(frame.len(), 108 * 192 * 3);
    let top = &frame[0..3];
    let bottom = &frame[108 * 100 * 3..][..3];
    assert!(top[0] > 200 && top[2] < 20);
    assert!(bottom[2] > 200 && bottom[0] < 20);
    let mut text_pixels = 0;
    for (index, pixel) in frame.chunks_exact(3).enumerate() {
        if pixel.iter().all(|v| *v > 150) {
            let x = index % 108;
            let y = index / 108;
            assert!(
                (65..97).contains(&x) && (165..181).contains(&y),
                "текст вне заданного места: {x}, {y}"
            );
            text_pixels += 1;
        }
    }
    assert!(text_pixels > 5, "текст отсутствует на кадре");
    let info = media::probe(&tc, Path::new(&file.path)).expect("ffprobe читает результат");
    assert_eq!((info.width, info.height), (1080, 1920));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn encoder_names_are_validated() {
    assert_eq!(encoder_name(Some("cpu")).unwrap(), "libx264");
    assert_eq!(encoder_name(Some("videotoolbox")).unwrap(), "h264_videotoolbox");
    assert_eq!(encoder_name(Some("mf")).unwrap(), "h264_mf");
    assert_eq!(encoder_name(Some("openh264")).unwrap(), "libopenh264");
    assert!(encoder_name(Some("no-such")).is_err());
    #[cfg(target_os = "macos")]
    assert_eq!(encoder_name(None).unwrap(), "h264_videotoolbox");
}

#[test]
fn formats_parse() {
    assert_eq!(Format::parse("9:16").unwrap().dims(), (1080, 1920));
    assert_eq!(Format::parse("4:5").unwrap().dims(), (1080, 1350));
    assert_eq!(Format::parse("1:1").unwrap().dims(), (1080, 1080));
    assert_eq!(Format::parse("4:3").unwrap().dims(), (1440, 1080));
    assert_eq!(Format::parse("16:9").unwrap().dims(), (1920, 1080));
    assert_eq!(Format::parse("21:9").unwrap().dims(), (2560, 1080));
    assert_eq!(Format::parse("3:4").unwrap().dims(), (1080, 1440));
    assert_eq!(Format::parse("2:3").unwrap().dims(), (1080, 1620));
    assert!(Format::parse("5:7").is_err());
}

#[test]
fn blur_mode_builds_split_boxblur_overlay_graph() {
    let g = filter_graph_mode(
        Format::Vertical,
        true,
        "blur",
        None,
        50.0,
        86.0,
        40.0,
        50.0,
        None,
        None,
    );
    assert!(g.contains("boxblur=22:2"));
    assert!(g.contains("force_original_aspect_ratio=decrease"));
    assert!(!g.contains("vstack"), "blur не должен включать 50/50 второго видео");
}

#[test]
fn crop_zoom_and_xy_pan_build_exact_ffmpeg_expressions_and_vt_allows_sw() {
    let g = filter_graph_custom_source_with_crop(
        "0:v",
        Format::Vertical,
        false,
        "clean",
        None,
        50.0,
        86.0,
        40.0,
        25.0,
        75.0,
        130.0,
        None,
        None,
    );
    assert!(g.contains("scale=1404:2496:force_original_aspect_ratio=increase"), "g={g}");
    assert!(g.contains("crop=1080:1920:(iw-1080)*0.2500:(ih-1920)*0.7500"), "g={g}");

    let media = MediaInfo {
        path: "/tmp/vc-source.mp4".into(),
        duration: 10.0,
        width: 1080,
        height: 1920,
        fps: 30.0,
        has_audio: false,
        size_bytes: 1,
        video_codec: "h264".into(),
        audio_codec: None,
        pix_fmt: Some("yuv420p".into()),
    };
    let vt_args = build_args_with_offset_crop(
        Path::new("/tmp/vc-source.mp4"),
        &media,
        Format::Vertical,
        0.0,
        5.0,
        None,
        0.0,
        "clean",
        None,
        None,
        50.0,
        86.0,
        40.0,
        50.0,
        50.0,
        100.0,
        None,
        None,
        "h264_videotoolbox",
        Path::new("/tmp/vc-out.mp4"),
    );
    let joined = vt_args.join(" ");
    assert!(joined.contains("-c:v h264_videotoolbox -allow_sw 1"), "joined={joined}");
}

#[test]
fn exports_blur_with_music_ducking_speed_cover_and_passport() {
    let _guard = crate::ffmpeg::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(tc) = Toolchain::discover() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("vc2-test-adv-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");

    let source = dir.join("wide_talk.mp4");
    let st = std::process::Command::new(&tc.ffmpeg)
        .args([
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=30:duration=1.6",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=300:duration=1.6",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-c:a",
            "aac",
        ])
        .arg(&source)
        .status()
        .unwrap();
    assert!(st.success());

    let music = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/music/01-lofi-chill.m4a");
    assert!(music.is_file(), "встроенный трек должен лежать в resources/music");

    let options = ExportOptions {
        input: source.to_string_lossy().into_owned(),
        project: "adv-pack".to_string(),
        format: "9:16".to_string(),
        moments: vec![Moment {
            id: 1,
            start: 0.0,
            end: 1.5,
            duration: 1.5,
            score: 92,
            loudness: -18.0,
            speech_ratio: 0.9,
            basis: "speech".to_string(),
            hook: Some("Главный секрет удержания".to_string()),
            reason: None,
        }],
        second_video: None,
        composition: "blur".to_string(),
        banner: None,
        banner_x: 50.0,
        banner_y: 86.0,
        banner_scale: 40.0,
        output_dir: Some(dir.to_string_lossy().into_owned()),
        subs: SubtitleOptions::default(),
        clip_subs: Default::default(),
        resource_percent: Some(60),
        encoder: Some("libx264".to_string()),
        crop_track: false,
        crop_x: 50.0,
        crop_y: 50.0,
        crop_zoom: 100.0,
        crop_smooth: 70.0,
        crop_dead_zone: 8.0,
        second_random_offset: false,
        hook_enabled: true,
        hook_duration: 2.0,
        hook_y: 18.0,
        speed: 1.15,
        music_path: Some(music.to_string_lossy().into_owned()),
        music_volume: 25.0,
        music_ducking: true,
        trim_silence: false,
        named_files: true,
        generate_covers: true,
    };

    let res = export(&tc, &options, &mut |_| {}).expect("продвинутый экспорт проходит");
    assert_eq!(res.files.len(), 1);
    let f = &res.files[0];
    assert!(f.path.contains("01_Главный_секрет_удержания.mp4"), "имя файла: {}", f.path);
    assert!(f.cover_path.as_deref().map(|p| Path::new(p).is_file()).unwrap_or(false));
    assert!(f.description.as_deref().unwrap_or("").contains("#shorts"));
    assert!(dir.join("ПАСПОРТ_ПАЧКИ.txt").is_file());
    let info = media::probe(&tc, Path::new(&f.path)).unwrap();
    assert_eq!((info.width, info.height), (1080, 1920));
    assert!(info.has_audio);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn exports_short_clip_into_cyrillic_spaced_path_with_auto_encoder_fallback() {
    let _guard = crate::ffmpeg::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(tc) = Toolchain::discover() else {
        return;
    };
    let dir = std::env::temp_dir()
        .join(format!("vc2-кириллица тест-{}", std::process::id()))
        .join("Папка с пробелами");
    let _ = fs::remove_dir_all(dir.parent().unwrap());
    fs::create_dir_all(&dir).expect("cyrillic temp dir");

    let source = dir.join("Исходник ролик.mp4");
    let st = std::process::Command::new(&tc.ffmpeg)
        .args([
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=green:s=320x180:d=0.8",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
        ])
        .arg(&source)
        .status()
        .unwrap();
    assert!(st.success());

    let options = ExportOptions {
        input: source.to_string_lossy().into_owned(),
        project: "Мой Проект 2026".to_string(),
        format: "9:16".to_string(),
        moments: vec![Moment {
            id: 7,
            start: 0.1,
            end: 0.5,
            duration: 0.4,
            score: 80,
            loudness: -20.0,
            speech_ratio: 0.0,
            basis: "motion".to_string(),
            hook: None,
            reason: None,
        }],
        second_video: None,
        composition: "clean".to_string(),
        banner: None,
        banner_x: 50.0,
        banner_y: 86.0,
        banner_scale: 40.0,
        output_dir: Some(dir.to_string_lossy().into_owned()),
        subs: SubtitleOptions::default(),
        clip_subs: Default::default(),
        resource_percent: Some(50),
        encoder: None,
        crop_track: false,
        crop_x: 30.0,
        crop_y: 65.0,
        crop_zoom: 120.0,
        crop_smooth: 70.0,
        crop_dead_zone: 8.0,
        second_random_offset: false,
        hook_enabled: false,
        hook_duration: 3.0,
        hook_y: 18.0,
        speed: 1.0,
        music_path: None,
        music_volume: 20.0,
        music_ducking: true,
        trim_silence: false,
        named_files: false,
        generate_covers: false,
    };

    let res = export(&tc, &options, &mut |_| {}).expect("экспорт с кириллицей и auto-откатом");
    assert_eq!(res.files.len(), 1);
    assert!(Path::new(&res.files[0].path).is_file());
    let _ = fs::remove_dir_all(dir.parent().unwrap());
}
