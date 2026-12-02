use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use teloxide::types::{ChatId, ParseMode};

#[derive(Debug, Parser)]
#[command(author, version, about)]
pub struct Options {
    #[arg(
        short,
        long,
        global = true,
        allow_negative_numbers = true,
        value_parser = parse_chat_id
    )]
    pub chat_id: Option<ChatId>,
    #[arg(short, long, global = true, value_enum, default_value = "plain-text")]
    pub message_type: MessageType,
    #[arg(short, long, global = true)]
    pub silent: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Send a text message (reads from stdin if message is omitted or `-`)
    Text(TextArgs),
    /// Send one or more photos
    Photo(PhotoArgs),
    /// Send one or more videos
    Video(VideoArgs),
    /// Send one or more audio files
    Audio(AudioArgs),
    /// Send an animation (GIF or silent H.264/MPEG-4 AVC video)
    Animation(AnimationArgs),
    /// Send a voice message
    Voice(VoiceArgs),
    /// Send a rounded square video note
    VideoNote(VideoNoteArgs),
    /// Send one or more arbitrary files as documents
    #[command(alias = "file")]
    Document(DocumentArgs),
    /// Auto-detect media types by extension and send (grouping compatible items)
    Media(MediaArgs),
}

#[derive(Debug, Args)]
pub struct CaptionArgs {
    /// Caption text for the message or first media item
    #[arg(long, conflicts_with = "caption_stdin")]
    pub caption: Option<String>,
    /// Read caption text from stdin
    #[arg(long)]
    pub caption_stdin: bool,
}

#[derive(Debug, Args)]
pub struct TextArgs {
    /// Message text (reads from stdin if omitted or `-`)
    pub message: Option<String>,
}

#[derive(Debug, Args)]
pub struct PhotoArgs {
    /// Photo file path(s), or `-` to read from stdin
    #[arg(required = true)]
    pub files: Vec<PathBuf>,
    #[command(flatten)]
    pub caption: CaptionArgs,
    /// Override file name when uploading
    #[arg(long)]
    pub file_name: Option<String>,
    /// Cover photo(s) with a spoiler animation
    #[arg(long)]
    pub spoiler: bool,
}

#[derive(Debug, Args)]
pub struct VideoArgs {
    /// Video file path(s), or `-` to read from stdin
    #[arg(required = true)]
    pub files: Vec<PathBuf>,
    #[command(flatten)]
    pub caption: CaptionArgs,
    /// Override file name when uploading
    #[arg(long)]
    pub file_name: Option<String>,
    /// Cover video(s) with a spoiler animation
    #[arg(long)]
    pub spoiler: bool,
    /// Mark uploaded video(s) as suitable for streaming
    #[arg(long)]
    pub supports_streaming: bool,
    /// Custom thumbnail JPEG file path
    #[arg(long)]
    pub thumb: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct AudioArgs {
    /// Audio file path(s), or `-` to read from stdin
    #[arg(required = true)]
    pub files: Vec<PathBuf>,
    #[command(flatten)]
    pub caption: CaptionArgs,
    /// Override file name when uploading
    #[arg(long)]
    pub file_name: Option<String>,
    /// Performer name
    #[arg(long)]
    pub performer: Option<String>,
    /// Track title
    #[arg(long)]
    pub title: Option<String>,
    /// Custom thumbnail JPEG file path
    #[arg(long)]
    pub thumb: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct AnimationArgs {
    /// Animation file path, or `-` to read from stdin
    pub file: PathBuf,
    #[command(flatten)]
    pub caption: CaptionArgs,
    /// Override file name when uploading
    #[arg(long)]
    pub file_name: Option<String>,
    /// Cover animation with a spoiler animation
    #[arg(long)]
    pub spoiler: bool,
    /// Custom thumbnail JPEG file path
    #[arg(long)]
    pub thumb: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct VoiceArgs {
    /// Voice file path, or `-` to read from stdin
    pub file: PathBuf,
    #[command(flatten)]
    pub caption: CaptionArgs,
    /// Override file name when uploading
    #[arg(long)]
    pub file_name: Option<String>,
}

#[derive(Debug, Args)]
pub struct VideoNoteArgs {
    /// Video note file path, or `-` to read from stdin
    pub file: PathBuf,
    /// Override file name when uploading
    #[arg(long)]
    pub file_name: Option<String>,
    /// Custom thumbnail JPEG file path
    #[arg(long)]
    pub thumb: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct DocumentArgs {
    /// File path(s), or `-` to read from stdin
    #[arg(required = true)]
    pub files: Vec<PathBuf>,
    #[command(flatten)]
    pub caption: CaptionArgs,
    /// Override file name when uploading
    #[arg(long)]
    pub file_name: Option<String>,
    /// Custom thumbnail JPEG file path
    #[arg(long)]
    pub thumb: Option<PathBuf>,
    /// Disable automatic server-side content type detection
    #[arg(long)]
    pub disable_content_type_detection: bool,
}

#[derive(Debug, Args)]
pub struct MediaArgs {
    /// File path(s), or `-` to read from stdin
    #[arg(required = true)]
    pub files: Vec<PathBuf>,
    #[command(flatten)]
    pub caption: CaptionArgs,
    /// Override file name when uploading
    #[arg(long)]
    pub file_name: Option<String>,
    /// Cover compatible media items with a spoiler animation
    #[arg(long)]
    pub spoiler: bool,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub enum MessageType {
    PlainText,
    Markdown,
    Html,
}

impl MessageType {
    pub fn parse_mode(self) -> Option<ParseMode> {
        match self {
            MessageType::PlainText => None,
            MessageType::Markdown => Some(ParseMode::MarkdownV2),
            MessageType::Html => Some(ParseMode::Html),
        }
    }
}

fn parse_chat_id(s: &str) -> Result<ChatId, String> {
    let num = s.parse().map_err(|_| format!("`{s}` isn't a chat id"))?;
    Ok(ChatId(num))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_cli() {
        use clap::CommandFactory;
        Options::command().debug_assert();
    }

    #[test]
    fn parse_legacy_text_mode() {
        let opts = Options::try_parse_from(["tg-send", "-c", "123"]).unwrap();
        assert_eq!(opts.chat_id, Some(ChatId(123)));
        assert_eq!(opts.message_type, MessageType::PlainText);
        assert!(!opts.silent);
        assert!(opts.command.is_none());

        let opts =
            Options::try_parse_from(["tg-send", "-c", "-100123", "-m", "markdown", "-s"]).unwrap();
        assert_eq!(opts.chat_id, Some(ChatId(-100123)));
        assert_eq!(opts.message_type, MessageType::Markdown);
        assert!(opts.silent);
        assert!(opts.command.is_none());
    }

    #[test]
    fn parse_text_subcommand() {
        let opts = Options::try_parse_from(["tg-send", "-c", "123", "text"]).unwrap();
        match opts.command {
            Some(Command::Text(args)) => assert!(args.message.is_none()),
            other => panic!("unexpected command: {other:?}"),
        }

        let opts = Options::try_parse_from(["tg-send", "-c", "123", "text", "hello"]).unwrap();
        match opts.command {
            Some(Command::Text(args)) => assert_eq!(args.message.as_deref(), Some("hello")),
            other => panic!("unexpected command: {other:?}"),
        }

        let opts = Options::try_parse_from(["tg-send", "-c", "123", "text", "-"]).unwrap();
        match opts.command {
            Some(Command::Text(args)) => assert_eq!(args.message.as_deref(), Some("-")),
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn parse_global_flags_before_and_after_subcommand() {
        let opts_before = Options::try_parse_from([
            "tg-send", "-c", "123", "-m", "markdown", "-s", "photo", "a.jpg",
        ])
        .unwrap();
        assert_eq!(opts_before.chat_id, Some(ChatId(123)));
        assert_eq!(opts_before.message_type, MessageType::Markdown);
        assert!(opts_before.silent);

        let opts_split =
            Options::try_parse_from(["tg-send", "-c", "123", "photo", "-m", "markdown", "a.jpg"])
                .unwrap();
        assert_eq!(opts_split.chat_id, Some(ChatId(123)));
        assert_eq!(opts_split.message_type, MessageType::Markdown);
        assert!(!opts_split.silent);

        let opts_after =
            Options::try_parse_from(["tg-send", "photo", "-c", "123", "-m", "html", "a.jpg"])
                .unwrap();
        assert_eq!(opts_after.chat_id, Some(ChatId(123)));
        assert_eq!(opts_after.message_type, MessageType::Html);
        assert!(!opts_after.silent);
    }

    #[test]
    fn parse_all_subcommands_and_options() {
        let opts = Options::try_parse_from([
            "tg-send",
            "-c",
            "1",
            "photo",
            "-",
            "--file-name",
            "stdin.png",
        ])
        .unwrap();
        match opts.command {
            Some(Command::Photo(args)) => {
                assert_eq!(args.files, vec![PathBuf::from("-")]);
                assert_eq!(args.file_name.as_deref(), Some("stdin.png"));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let opts = Options::try_parse_from([
            "tg-send",
            "-c",
            "1",
            "photo",
            "a.jpg",
            "b.png",
            "--caption",
            "pics",
            "--spoiler",
        ])
        .unwrap();
        match opts.command {
            Some(Command::Photo(args)) => {
                assert_eq!(
                    args.files,
                    vec![PathBuf::from("a.jpg"), PathBuf::from("b.png")]
                );
                assert_eq!(args.caption.caption.as_deref(), Some("pics"));
                assert!(!args.caption.caption_stdin);
                assert!(args.spoiler);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let opts = Options::try_parse_from([
            "tg-send",
            "-c",
            "1",
            "video",
            "v.mp4",
            "--spoiler",
            "--supports-streaming",
            "--thumb",
            "t.jpg",
            "--caption-stdin",
            "--file-name",
            "clip.mp4",
        ])
        .unwrap();
        match opts.command {
            Some(Command::Video(args)) => {
                assert_eq!(args.files, vec![PathBuf::from("v.mp4")]);
                assert!(args.spoiler);
                assert!(args.supports_streaming);
                assert_eq!(args.thumb, Some(PathBuf::from("t.jpg")));
                assert!(args.caption.caption_stdin);
                assert_eq!(args.file_name.as_deref(), Some("clip.mp4"));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let opts = Options::try_parse_from([
            "tg-send",
            "-c",
            "1",
            "audio",
            "a.mp3",
            "--performer",
            "Artist",
            "--title",
            "Song",
            "--thumb",
            "cover.jpg",
        ])
        .unwrap();
        match opts.command {
            Some(Command::Audio(args)) => {
                assert_eq!(args.performer.as_deref(), Some("Artist"));
                assert_eq!(args.title.as_deref(), Some("Song"));
                assert_eq!(args.thumb, Some(PathBuf::from("cover.jpg")));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let opts = Options::try_parse_from([
            "tg-send",
            "-c",
            "1",
            "animation",
            "a.gif",
            "--spoiler",
            "--thumb",
            "t.jpg",
            "--caption",
            "anim",
            "--file-name",
            "loop.gif",
        ])
        .unwrap();
        match opts.command {
            Some(Command::Animation(args)) => {
                assert_eq!(args.file, PathBuf::from("a.gif"));
                assert!(args.spoiler);
                assert_eq!(args.thumb, Some(PathBuf::from("t.jpg")));
                assert_eq!(args.caption.caption.as_deref(), Some("anim"));
                assert_eq!(args.file_name.as_deref(), Some("loop.gif"));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let opts = Options::try_parse_from([
            "tg-send",
            "-c",
            "1",
            "voice",
            "v.ogg",
            "--caption",
            "hi",
            "--file-name",
            "note.ogg",
        ])
        .unwrap();
        match opts.command {
            Some(Command::Voice(args)) => {
                assert_eq!(args.file, PathBuf::from("v.ogg"));
                assert_eq!(args.caption.caption.as_deref(), Some("hi"));
                assert_eq!(args.file_name.as_deref(), Some("note.ogg"));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let opts = Options::try_parse_from([
            "tg-send",
            "-c",
            "1",
            "video-note",
            "vn.mp4",
            "--thumb",
            "t.jpg",
            "--file-name",
            "round.mp4",
        ])
        .unwrap();
        match opts.command {
            Some(Command::VideoNote(args)) => {
                assert_eq!(args.file, PathBuf::from("vn.mp4"));
                assert_eq!(args.thumb, Some(PathBuf::from("t.jpg")));
                assert_eq!(args.file_name.as_deref(), Some("round.mp4"));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let opts = Options::try_parse_from([
            "tg-send",
            "-c",
            "1",
            "document",
            "a.pdf",
            "--disable-content-type-detection",
            "--thumb",
            "t.jpg",
        ])
        .unwrap();
        match opts.command {
            Some(Command::Document(args)) => {
                assert_eq!(args.files, vec![PathBuf::from("a.pdf")]);
                assert!(args.disable_content_type_detection);
                assert_eq!(args.thumb, Some(PathBuf::from("t.jpg")));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let opts = Options::try_parse_from(["tg-send", "-c", "1", "file", "a.bin"]).unwrap();
        match opts.command {
            Some(Command::Document(args)) => {
                assert_eq!(args.files, vec![PathBuf::from("a.bin")]);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let opts = Options::try_parse_from([
            "tg-send",
            "-c",
            "1",
            "media",
            "a.jpg",
            "b.mp4",
            "--spoiler",
            "--caption",
            "album",
        ])
        .unwrap();
        match opts.command {
            Some(Command::Media(args)) => {
                assert_eq!(
                    args.files,
                    vec![PathBuf::from("a.jpg"), PathBuf::from("b.mp4")]
                );
                assert!(args.spoiler);
                assert_eq!(args.caption.caption.as_deref(), Some("album"));
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn caption_and_caption_stdin_conflict() {
        let res = Options::try_parse_from([
            "tg-send",
            "-c",
            "1",
            "photo",
            "a.jpg",
            "--caption",
            "hi",
            "--caption-stdin",
        ]);
        assert!(res.is_err());
    }
}
