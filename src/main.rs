use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::exit,
};

use anyhow::{ensure, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use teloxide::{
    payloads::{
        SendAnimationSetters, SendAudioSetters, SendDocumentSetters, SendMessageSetters,
        SendPhotoSetters, SendVideoNoteSetters, SendVideoSetters, SendVoiceSetters,
    },
    requests::Requester,
    types::{
        ChatId, InputFile, InputMedia, InputMediaAudio, InputMediaDocument, InputMediaPhoto,
        InputMediaVideo, Message, ParseMode,
    },
    Bot,
};

const MAX_MEDIA_GROUP_SIZE: usize = 10;

#[tokio::main]
async fn main() {
    run().await;
}

async fn run() {
    pretty_env_logger::init();
    let options = Options::parse();
    let silent = options.silent;

    match dispatch(options)
        .await
        .and_then(|msgs| format_messages(&msgs))
    {
        Ok(formatted) => {
            if !silent {
                println!("{formatted}");
            }
        }
        Err(e) => {
            if !silent {
                log::error!("{e:#}");
            }
            exit(1);
        }
    }
}

fn format_messages(messages: &[Message]) -> Result<String> {
    Ok(match messages {
        [msg] => serde_json::to_string_pretty(msg)?,
        msgs => serde_json::to_string_pretty(msgs)?,
    })
}

#[derive(Debug, Parser)]
#[command(author, version, about)]
struct Options {
    #[arg(
        short,
        long,
        global = true,
        allow_negative_numbers = true,
        value_parser = parse_chat_id
    )]
    chat_id: Option<ChatId>,
    #[arg(short, long, global = true, value_enum, default_value = "plain-text")]
    message_type: MessageType,
    #[arg(short, long, global = true)]
    silent: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, ValueEnum)]
enum MessageType {
    PlainText,
    Markdown,
    Html,
}

impl MessageType {
    fn parse_mode(self) -> Option<ParseMode> {
        match self {
            MessageType::PlainText => None,
            MessageType::Markdown => Some(ParseMode::MarkdownV2),
            MessageType::Html => Some(ParseMode::Html),
        }
    }
}

fn parse_chat_id(s: &str) -> std::result::Result<ChatId, String> {
    let num = s.parse().map_err(|_| format!("`{s}` isn't a chat id"))?;
    Ok(ChatId(num))
}

#[derive(Debug, Default, Args)]
struct CaptionArgs {
    /// Caption text for the message or first media item
    #[arg(long, conflicts_with = "caption_stdin")]
    caption: Option<String>,
    /// Read caption text from stdin
    #[arg(long)]
    caption_stdin: bool,
}

#[derive(Debug, Args)]
struct MediaCommon {
    /// File path(s), or `-` to read from stdin
    #[arg(required = true)]
    files: Vec<PathBuf>,
    #[command(flatten)]
    caption: CaptionArgs,
    /// Override file name when uploading
    #[arg(long)]
    file_name: Option<String>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Send a text message (reads from stdin if message is omitted or `-`)
    Text {
        /// Message text (reads from stdin if omitted or `-`)
        message: Option<String>,
    },
    /// Send one or more photos
    Photo {
        #[command(flatten)]
        common: MediaCommon,
        /// Cover photo(s) with a spoiler animation
        #[arg(long)]
        spoiler: bool,
    },
    /// Send one or more videos
    Video {
        #[command(flatten)]
        common: MediaCommon,
        /// Cover video(s) with a spoiler animation
        #[arg(long)]
        spoiler: bool,
        /// Mark uploaded video(s) as suitable for streaming
        #[arg(long)]
        supports_streaming: bool,
        /// Custom thumbnail JPEG file path
        #[arg(long)]
        thumb: Option<PathBuf>,
    },
    /// Send one or more audio files
    Audio {
        #[command(flatten)]
        common: MediaCommon,
        /// Performer name
        #[arg(long)]
        performer: Option<String>,
        /// Track title
        #[arg(long)]
        title: Option<String>,
        /// Custom thumbnail JPEG file path
        #[arg(long)]
        thumb: Option<PathBuf>,
    },
    /// Send an animation (GIF or silent H.264/MPEG-4 AVC video)
    Animation {
        /// Animation file path, or `-` to read from stdin
        file: PathBuf,
        #[command(flatten)]
        caption: CaptionArgs,
        /// Override file name when uploading
        #[arg(long)]
        file_name: Option<String>,
        /// Cover animation with a spoiler animation
        #[arg(long)]
        spoiler: bool,
        /// Custom thumbnail JPEG file path
        #[arg(long)]
        thumb: Option<PathBuf>,
    },
    /// Send a voice message
    Voice {
        /// Voice file path, or `-` to read from stdin
        file: PathBuf,
        #[command(flatten)]
        caption: CaptionArgs,
        /// Override file name when uploading
        #[arg(long)]
        file_name: Option<String>,
    },
    /// Send a rounded square video note
    VideoNote {
        /// Video note file path, or `-` to read from stdin
        file: PathBuf,
        /// Override file name when uploading
        #[arg(long)]
        file_name: Option<String>,
        /// Custom thumbnail JPEG file path
        #[arg(long)]
        thumb: Option<PathBuf>,
    },
    /// Send one or more arbitrary files as documents
    #[command(alias = "file")]
    Document {
        #[command(flatten)]
        common: MediaCommon,
        /// Custom thumbnail JPEG file path
        #[arg(long)]
        thumb: Option<PathBuf>,
        /// Disable automatic server-side content type detection
        #[arg(long)]
        disable_content_type_detection: bool,
    },
    /// Auto-detect media types by extension and send (grouping compatible items)
    Media {
        #[command(flatten)]
        common: MediaCommon,
        /// Cover compatible media items with a spoiler animation
        #[arg(long)]
        spoiler: bool,
    },
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum MediaKind {
    Photo,
    Video,
    Animation,
    Audio,
    Voice,
    VideoNote,
    Document,
}

impl MediaKind {
    fn group_key(self) -> Option<u8> {
        match self {
            MediaKind::Photo | MediaKind::Video => Some(0),
            MediaKind::Audio => Some(1),
            MediaKind::Document => Some(2),
            MediaKind::Animation | MediaKind::Voice | MediaKind::VideoNote => None,
        }
    }

    fn default_stdin_name(self) -> &'static str {
        match self {
            MediaKind::Photo => "photo",
            MediaKind::Video => "video",
            MediaKind::Animation => "animation",
            MediaKind::Audio => "audio",
            MediaKind::Voice => "voice",
            MediaKind::VideoNote => "video_note",
            MediaKind::Document => "file",
        }
    }
}

#[derive(Default)]
struct MediaOpts {
    spoiler: bool,
    supports_streaming: bool,
    thumb: Option<PathBuf>,
    performer: Option<String>,
    title: Option<String>,
    disable_content_type_detection: bool,
}

struct MediaRequest {
    files: Vec<PathBuf>,
    kinds: Vec<MediaKind>,
    file_name: Option<String>,
    caption: CaptionArgs,
    opts: MediaOpts,
}

impl MediaRequest {
    fn from_common(common: MediaCommon, kind: MediaKind, opts: MediaOpts) -> Self {
        let kinds = vec![kind; common.files.len()];
        Self {
            files: common.files,
            kinds,
            file_name: common.file_name,
            caption: common.caption,
            opts,
        }
    }
}

fn is_stdin(path: &Path) -> bool {
    path.as_os_str() == "-"
}

fn detect_kind(path: &Path, file_name: Option<&str>) -> MediaKind {
    let effective = file_name
        .map(Path::new)
        .or_else(|| (!is_stdin(path)).then_some(path));
    let ext = effective
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);

    match ext.as_deref() {
        Some("jpg" | "jpeg" | "png" | "webp") => MediaKind::Photo,
        Some("gif") => MediaKind::Animation,
        Some("mp4" | "m4v" | "mov" | "webm") => MediaKind::Video,
        Some("mp3" | "m4a" | "flac" | "wav" | "aac") => MediaKind::Audio,
        Some("ogg" | "oga" | "opus") => MediaKind::Voice,
        _ => MediaKind::Document,
    }
}

fn plan_batches(kinds: &[MediaKind]) -> Vec<Vec<usize>> {
    let mut batches: Vec<Vec<usize>> = Vec::new();
    let mut current_key: Option<u8> = None;

    for (idx, kind) in kinds.iter().enumerate() {
        let key = kind.group_key();
        let can_append = key.is_some()
            && key == current_key
            && batches
                .last()
                .is_some_and(|b| b.len() < MAX_MEDIA_GROUP_SIZE);

        if can_append {
            batches.last_mut().unwrap().push(idx);
        } else {
            batches.push(vec![idx]);
            current_key = key;
        }
    }

    batches
}

fn validate_media(req: &MediaRequest) -> Result<()> {
    ensure!(
        req.file_name.is_none() || req.files.len() <= 1,
        "--file-name cannot be used with multiple files"
    );

    let stdin_count = req.files.iter().filter(|p| is_stdin(p)).count();
    ensure!(stdin_count <= 1, "cannot read multiple files from stdin");
    ensure!(
        !(req.caption.caption_stdin && stdin_count > 0),
        "cannot read both file and caption from stdin"
    );

    for path in req
        .files
        .iter()
        .filter(|p| !is_stdin(p))
        .chain(req.opts.thumb.iter())
    {
        let meta =
            fs::metadata(path).with_context(|| format!("failed to access `{}`", path.display()))?;
        ensure!(!meta.is_dir(), "path `{}` is a directory", path.display());
    }

    Ok(())
}

fn read_stdin_text() -> Result<String> {
    let mut msg = String::new();
    io::stdin().read_to_string(&mut msg)?;
    Ok(msg)
}

fn load_input_file(path: &Path, file_name: Option<&str>, default_name: &str) -> Result<InputFile> {
    if is_stdin(path) {
        let mut buf = Vec::new();
        io::stdin().read_to_end(&mut buf)?;
        Ok(InputFile::memory(buf).file_name(file_name.unwrap_or(default_name).to_owned()))
    } else {
        let mut input = InputFile::file(path);
        if let Some(name) = file_name {
            input = input.file_name(name.to_owned());
        }
        Ok(input)
    }
}

macro_rules! apply_caption {
    ($req:expr, $caption:expr, $parse_mode:expr) => {{
        let mut req = $req;
        if let Some(caption) = $caption {
            req = req.caption(caption);
            if let Some(mode) = $parse_mode {
                req = req.parse_mode(mode);
            }
        }
        req
    }};
}

async fn dispatch(options: Options) -> Result<Vec<Message>> {
    let chat_id = options.chat_id.context("missing required --chat-id")?;
    let parse_mode = options.message_type.parse_mode();

    let req = match options.command {
        None => {
            return send_text(&Bot::from_env(), chat_id, parse_mode, read_stdin_text()?).await;
        }
        Some(Command::Text { message }) => {
            let msg = match message.as_deref() {
                None | Some("-") => read_stdin_text()?,
                Some(text) => text.to_owned(),
            };
            return send_text(&Bot::from_env(), chat_id, parse_mode, msg).await;
        }
        Some(Command::Photo { common, spoiler }) => MediaRequest::from_common(
            common,
            MediaKind::Photo,
            MediaOpts {
                spoiler,
                ..Default::default()
            },
        ),
        Some(Command::Video {
            common,
            spoiler,
            supports_streaming,
            thumb,
        }) => MediaRequest::from_common(
            common,
            MediaKind::Video,
            MediaOpts {
                spoiler,
                supports_streaming,
                thumb,
                ..Default::default()
            },
        ),
        Some(Command::Audio {
            common,
            performer,
            title,
            thumb,
        }) => MediaRequest::from_common(
            common,
            MediaKind::Audio,
            MediaOpts {
                performer,
                title,
                thumb,
                ..Default::default()
            },
        ),
        Some(Command::Animation {
            file,
            caption,
            file_name,
            spoiler,
            thumb,
        }) => MediaRequest {
            files: vec![file],
            kinds: vec![MediaKind::Animation],
            file_name,
            caption,
            opts: MediaOpts {
                spoiler,
                thumb,
                ..Default::default()
            },
        },
        Some(Command::Voice {
            file,
            caption,
            file_name,
        }) => MediaRequest {
            files: vec![file],
            kinds: vec![MediaKind::Voice],
            file_name,
            caption,
            opts: MediaOpts::default(),
        },
        Some(Command::VideoNote {
            file,
            file_name,
            thumb,
        }) => MediaRequest {
            files: vec![file],
            kinds: vec![MediaKind::VideoNote],
            file_name,
            caption: CaptionArgs::default(),
            opts: MediaOpts {
                thumb,
                ..Default::default()
            },
        },
        Some(Command::Document {
            common,
            thumb,
            disable_content_type_detection,
        }) => MediaRequest::from_common(
            common,
            MediaKind::Document,
            MediaOpts {
                thumb,
                disable_content_type_detection,
                ..Default::default()
            },
        ),
        Some(Command::Media { common, spoiler }) => {
            let kinds = common
                .files
                .iter()
                .map(|p| detect_kind(p, common.file_name.as_deref()))
                .collect();
            MediaRequest {
                files: common.files,
                kinds,
                file_name: common.file_name,
                caption: common.caption,
                opts: MediaOpts {
                    spoiler,
                    ..Default::default()
                },
            }
        }
    };

    validate_media(&req)?;
    let bot = Bot::from_env();
    send_media(&bot, chat_id, parse_mode, req).await
}

async fn send_text(
    bot: &Bot,
    chat_id: ChatId,
    parse_mode: Option<ParseMode>,
    msg: String,
) -> Result<Vec<Message>> {
    let mut req = bot.send_message(chat_id, msg);
    if let Some(mode) = parse_mode {
        req = req.parse_mode(mode);
    }
    Ok(vec![req.await?])
}

async fn send_media(
    bot: &Bot,
    chat_id: ChatId,
    parse_mode: Option<ParseMode>,
    req: MediaRequest,
) -> Result<Vec<Message>> {
    let mut caption = if let Some(text) = req.caption.caption {
        Some(text)
    } else if req.caption.caption_stdin {
        Some(read_stdin_text()?)
    } else {
        None
    };

    let thumb = req.opts.thumb.as_deref().map(InputFile::file);
    let mut messages = Vec::with_capacity(req.files.len());

    for batch in plan_batches(&req.kinds) {
        if batch.len() == 1 {
            let idx = batch[0];
            let kind = req.kinds[idx];
            let file = load_input_file(
                &req.files[idx],
                req.file_name.as_deref(),
                kind.default_stdin_name(),
            )?;
            let msg = send_single(
                bot,
                chat_id,
                parse_mode,
                kind,
                file,
                caption.take(),
                thumb.clone(),
                &req.opts,
            )
            .await?;
            messages.push(msg);
        } else {
            let mut media = Vec::with_capacity(batch.len());
            for idx in batch {
                let kind = req.kinds[idx];
                let file = load_input_file(
                    &req.files[idx],
                    req.file_name.as_deref(),
                    kind.default_stdin_name(),
                )?;
                media.push(build_input_media(
                    kind,
                    file,
                    caption.take(),
                    parse_mode,
                    thumb.clone(),
                    &req.opts,
                ));
            }
            messages.extend(bot.send_media_group(chat_id, media).await?);
        }
    }

    Ok(messages)
}

#[allow(clippy::too_many_arguments)]
async fn send_single(
    bot: &Bot,
    chat_id: ChatId,
    parse_mode: Option<ParseMode>,
    kind: MediaKind,
    file: InputFile,
    caption: Option<String>,
    thumb: Option<InputFile>,
    opts: &MediaOpts,
) -> Result<Message> {
    Ok(match kind {
        MediaKind::Photo => {
            let mut req = apply_caption!(bot.send_photo(chat_id, file), caption, parse_mode);
            if opts.spoiler {
                req = req.has_spoiler(true);
            }
            req.await?
        }
        MediaKind::Video => {
            let mut req = apply_caption!(bot.send_video(chat_id, file), caption, parse_mode);
            if opts.spoiler {
                req = req.has_spoiler(true);
            }
            if opts.supports_streaming {
                req = req.supports_streaming(true);
            }
            if let Some(t) = thumb {
                req = req.thumb(t);
            }
            req.await?
        }
        MediaKind::Animation => {
            let mut req = apply_caption!(bot.send_animation(chat_id, file), caption, parse_mode);
            if opts.spoiler {
                req = req.has_spoiler(true);
            }
            if let Some(t) = thumb {
                req = req.thumb(t);
            }
            req.await?
        }
        MediaKind::Audio => {
            let mut req = apply_caption!(bot.send_audio(chat_id, file), caption, parse_mode);
            if let Some(performer) = &opts.performer {
                req = req.performer(performer.clone());
            }
            if let Some(title) = &opts.title {
                req = req.title(title.clone());
            }
            if let Some(t) = thumb {
                req = req.thumb(t);
            }
            req.await?
        }
        MediaKind::Voice => {
            apply_caption!(bot.send_voice(chat_id, file), caption, parse_mode).await?
        }
        MediaKind::VideoNote => {
            let mut req = bot.send_video_note(chat_id, file);
            if let Some(t) = thumb {
                req = req.thumb(t);
            }
            req.await?
        }
        MediaKind::Document => {
            let mut req = apply_caption!(bot.send_document(chat_id, file), caption, parse_mode);
            if let Some(t) = thumb {
                req = req.thumb(t);
            }
            if opts.disable_content_type_detection {
                req = req.disable_content_type_detection(true);
            }
            req.await?
        }
    })
}

fn build_input_media(
    kind: MediaKind,
    file: InputFile,
    caption: Option<String>,
    parse_mode: Option<ParseMode>,
    thumb: Option<InputFile>,
    opts: &MediaOpts,
) -> InputMedia {
    match kind {
        MediaKind::Photo => {
            let mut item = apply_caption!(InputMediaPhoto::new(file), caption, parse_mode);
            if opts.spoiler {
                item = item.spoiler();
            }
            InputMedia::Photo(item)
        }
        MediaKind::Video => {
            let mut item = apply_caption!(InputMediaVideo::new(file), caption, parse_mode);
            if opts.spoiler {
                item = item.spoiler();
            }
            if opts.supports_streaming {
                item = item.supports_streaming(true);
            }
            if let Some(t) = thumb {
                item = item.thumb(t);
            }
            InputMedia::Video(item)
        }
        MediaKind::Audio => {
            let mut item = apply_caption!(InputMediaAudio::new(file), caption, parse_mode);
            if let Some(performer) = &opts.performer {
                item = item.performer(performer.clone());
            }
            if let Some(title) = &opts.title {
                item = item.title(title.clone());
            }
            if let Some(t) = thumb {
                item = item.thumb(t);
            }
            InputMedia::Audio(item)
        }
        MediaKind::Document => {
            let mut item = apply_caption!(InputMediaDocument::new(file), caption, parse_mode);
            if let Some(t) = thumb {
                item = item.thumb(t);
            }
            if opts.disable_content_type_detection {
                item.disable_content_type_detection = Some(true);
            }
            InputMedia::Document(item)
        }
        MediaKind::Animation | MediaKind::Voice | MediaKind::VideoNote => {
            unreachable!("single-only media types cannot appear in multi-item batches")
        }
    }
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
    fn batches_group_and_chunk() {
        assert_eq!(
            plan_batches(&[MediaKind::Photo, MediaKind::Video]),
            vec![vec![0, 1]]
        );
        assert_eq!(
            plan_batches(&[MediaKind::Photo; 11]),
            vec![(0..10).collect(), vec![10]]
        );
        assert_eq!(
            plan_batches(&[MediaKind::Photo, MediaKind::Document]),
            vec![vec![0], vec![1]]
        );
        assert_eq!(
            plan_batches(&[MediaKind::Animation, MediaKind::Voice, MediaKind::VideoNote]),
            vec![vec![0], vec![1], vec![2]]
        );
    }
}
