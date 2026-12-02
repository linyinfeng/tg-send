use std::path::Path;

use crate::input::is_stdin_path;

pub const MAX_MEDIA_GROUP_SIZE: usize = 10;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum DetectedMediaKind {
    Photo,
    Animation,
    Video,
    Audio,
    Voice,
    Document,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum BatchClass {
    Visual,
    Audio,
    Document,
    SingleOnly,
}

impl DetectedMediaKind {
    fn batch_class(self) -> BatchClass {
        match self {
            DetectedMediaKind::Photo | DetectedMediaKind::Video => BatchClass::Visual,
            DetectedMediaKind::Audio => BatchClass::Audio,
            DetectedMediaKind::Document => BatchClass::Document,
            DetectedMediaKind::Animation | DetectedMediaKind::Voice => BatchClass::SingleOnly,
        }
    }

    pub fn default_stdin_name(self) -> &'static str {
        match self {
            DetectedMediaKind::Photo => "photo",
            DetectedMediaKind::Animation => "animation",
            DetectedMediaKind::Video => "video",
            DetectedMediaKind::Audio => "audio",
            DetectedMediaKind::Voice => "voice",
            DetectedMediaKind::Document => "file",
        }
    }
}

pub fn detect_media_kind(path: &Path, file_name_override: Option<&str>) -> DetectedMediaKind {
    let effective_path = if is_stdin_path(path) {
        file_name_override.map(Path::new)
    } else {
        Some(path)
    };

    let ext = effective_path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);

    match ext.as_deref() {
        Some("jpg" | "jpeg" | "png" | "webp") => DetectedMediaKind::Photo,
        Some("gif") => DetectedMediaKind::Animation,
        Some("mp4" | "m4v" | "mov" | "webm") => DetectedMediaKind::Video,
        Some("mp3" | "m4a" | "flac" | "wav" | "aac") => DetectedMediaKind::Audio,
        Some("ogg" | "oga" | "opus") => DetectedMediaKind::Voice,
        _ => DetectedMediaKind::Document,
    }
}

pub fn plan_media_batches(kinds: &[DetectedMediaKind]) -> Vec<Vec<usize>> {
    let mut batches: Vec<Vec<usize>> = Vec::new();
    let mut current_class: Option<BatchClass> = None;

    for (idx, kind) in kinds.iter().enumerate() {
        let class = kind.batch_class();
        let can_append = match (batches.last(), current_class) {
            (Some(batch), Some(cur)) => {
                cur != BatchClass::SingleOnly && cur == class && batch.len() < MAX_MEDIA_GROUP_SIZE
            }
            _ => false,
        };

        if can_append {
            if let Some(batch) = batches.last_mut() {
                batch.push(idx);
            }
        } else {
            batches.push(vec![idx]);
            current_class = Some(class);
        }
    }

    batches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_media_kind_extensions() {
        let cases = [
            ("pic.JPG", None, DetectedMediaKind::Photo),
            ("pic.jpeg", None, DetectedMediaKind::Photo),
            ("pic.png", None, DetectedMediaKind::Photo),
            ("pic.webp", None, DetectedMediaKind::Photo),
            ("anim.GIF", None, DetectedMediaKind::Animation),
            ("vid.mp4", None, DetectedMediaKind::Video),
            ("vid.m4v", None, DetectedMediaKind::Video),
            ("vid.mov", None, DetectedMediaKind::Video),
            ("vid.WEBM", None, DetectedMediaKind::Video),
            ("song.mp3", None, DetectedMediaKind::Audio),
            ("song.m4a", None, DetectedMediaKind::Audio),
            ("song.flac", None, DetectedMediaKind::Audio),
            ("song.wav", None, DetectedMediaKind::Audio),
            ("song.aac", None, DetectedMediaKind::Audio),
            ("msg.ogg", None, DetectedMediaKind::Voice),
            ("msg.oga", None, DetectedMediaKind::Voice),
            ("msg.OPUS", None, DetectedMediaKind::Voice),
            ("doc.pdf", None, DetectedMediaKind::Document),
            ("archive.tar.gz", None, DetectedMediaKind::Document),
            ("README", None, DetectedMediaKind::Document),
            ("-", None, DetectedMediaKind::Document),
            ("-", Some("image.png"), DetectedMediaKind::Photo),
            ("-", Some("voice.ogg"), DetectedMediaKind::Voice),
        ];

        for (path, file_name, expected) in cases {
            assert_eq!(
                detect_media_kind(Path::new(path), file_name),
                expected,
                "path={path}, file_name={file_name:?}"
            );
        }
    }

    #[test]
    fn plan_media_batches_grouping_and_chunking() {
        assert_eq!(
            plan_media_batches(&[DetectedMediaKind::Photo]),
            vec![vec![0]]
        );

        assert_eq!(
            plan_media_batches(&[DetectedMediaKind::Photo, DetectedMediaKind::Video]),
            vec![vec![0, 1]]
        );

        let eleven_photos = vec![DetectedMediaKind::Photo; 11];
        assert_eq!(
            plan_media_batches(&eleven_photos),
            vec![(0..10).collect::<Vec<_>>(), vec![10]]
        );

        let twelve_photos = vec![DetectedMediaKind::Photo; 12];
        assert_eq!(
            plan_media_batches(&twelve_photos),
            vec![(0..10).collect::<Vec<_>>(), vec![10, 11]]
        );

        assert_eq!(
            plan_media_batches(&[DetectedMediaKind::Audio, DetectedMediaKind::Audio]),
            vec![vec![0, 1]]
        );

        assert_eq!(
            plan_media_batches(&[DetectedMediaKind::Document, DetectedMediaKind::Document]),
            vec![vec![0, 1]]
        );

        assert_eq!(
            plan_media_batches(&[DetectedMediaKind::Photo, DetectedMediaKind::Document]),
            vec![vec![0], vec![1]]
        );

        assert_eq!(
            plan_media_batches(&[
                DetectedMediaKind::Animation,
                DetectedMediaKind::Animation,
                DetectedMediaKind::Voice,
                DetectedMediaKind::Voice,
            ]),
            vec![vec![0], vec![1], vec![2], vec![3]]
        );
    }
}
