use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::exit,
};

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

    match dispatch(options).await.and_then(|o| format_output(&o)) {
        Ok(formatted) => {
            if !silent {
                println!("{formatted}");
            }
        }
        Err(e) => {
            if !silent {
                log::error!("{e}");
            }
            exit(1);
        }
    }
}

#[derive(Clone, Copy)]
struct SendContext<'a> {
    bot: &'a Bot,
    chat_id: ChatId,
    parse_mode: Option<ParseMode>,
}

#[derive(Clone, Default)]
struct MediaItemOptions<'a> {
    spoiler: bool,
    supports_streaming: bool,
    thumb: Option<InputFile>,
    performer: Option<&'a str>,
    title: Option<&'a str>,
    disable_content_type_detection: bool,
}

async fn dispatch(options: Options) -> Result<SendOutput, Error> {
    let chat_id = options.chat_id.ok_or(Error::MissingChatId)?;
    validate_options(&options)?;

    let parse_mode = options.message_type.parse_mode();
    let bot = Bot::from_env();
    let ctx = SendContext {
        bot: &bot,
        chat_id,
        parse_mode,
    };

    match options.command {
        None => {
            let msg = read_stdin_text()?;
            let sent = send_text(ctx, msg).await?;
            Ok(SendOutput::Single(Box::new(sent)))
        }
        Some(Command::Text(args)) => {
            let msg = match args.message.as_deref() {
                None | Some("-") => read_stdin_text()?,
                Some(text) => text.to_owned(),
            };
            let sent = send_text(ctx, msg).await?;
            Ok(SendOutput::Single(Box::new(sent)))
        }
        Some(Command::Photo(args)) => {
            let kinds = vec![DetectedMediaKind::Photo; args.files.len()];
            let opts = MediaItemOptions {
                spoiler: args.spoiler,
                ..Default::default()
            };
            send_media_items(
                ctx,
                &args.files,
                &kinds,
                args.file_name.as_deref(),
                &args.caption,
                &opts,
            )
            .await
        }
        Some(Command::Video(args)) => {
            let kinds = vec![DetectedMediaKind::Video; args.files.len()];
            let opts = MediaItemOptions {
                spoiler: args.spoiler,
                supports_streaming: args.supports_streaming,
                thumb: args.thumb.as_deref().map(InputFile::file),
                ..Default::default()
            };
            send_media_items(
                ctx,
                &args.files,
                &kinds,
                args.file_name.as_deref(),
                &args.caption,
                &opts,
            )
            .await
        }
        Some(Command::Audio(args)) => {
            let kinds = vec![DetectedMediaKind::Audio; args.files.len()];
            let opts = MediaItemOptions {
                performer: args.performer.as_deref(),
                title: args.title.as_deref(),
                thumb: args.thumb.as_deref().map(InputFile::file),
                ..Default::default()
            };
            send_media_items(
                ctx,
                &args.files,
                &kinds,
                args.file_name.as_deref(),
                &args.caption,
                &opts,
            )
            .await
        }
        Some(Command::Animation(args)) => {
            let opts = MediaItemOptions {
                spoiler: args.spoiler,
                thumb: args.thumb.as_deref().map(InputFile::file),
                ..Default::default()
            };
            send_media_items(
                ctx,
                std::slice::from_ref(&args.file),
                &[DetectedMediaKind::Animation],
                args.file_name.as_deref(),
                &args.caption,
                &opts,
            )
            .await
        }
        Some(Command::Voice(args)) => {
            send_media_items(
                ctx,
                std::slice::from_ref(&args.file),
                &[DetectedMediaKind::Voice],
                args.file_name.as_deref(),
                &args.caption,
                &MediaItemOptions::default(),
            )
            .await
        }
        Some(Command::VideoNote(args)) => send_video_note(ctx, &args).await,
        Some(Command::Document(args)) => {
            let kinds = vec![DetectedMediaKind::Document; args.files.len()];
            let opts = MediaItemOptions {
                thumb: args.thumb.as_deref().map(InputFile::file),
                disable_content_type_detection: args.disable_content_type_detection,
                ..Default::default()
            };
            send_media_items(
                ctx,
                &args.files,
                &kinds,
                args.file_name.as_deref(),
                &args.caption,
                &opts,
            )
            .await
        }
        Some(Command::Media(args)) => {
            let kinds: Vec<DetectedMediaKind> = args
                .files
                .iter()
                .map(|path| detect_media_kind(path, args.file_name.as_deref()))
                .collect();
            let opts = MediaItemOptions {
                spoiler: args.spoiler,
                ..Default::default()
            };
            send_media_items(
                ctx,
                &args.files,
                &kinds,
                args.file_name.as_deref(),
                &args.caption,
                &opts,
            )
            .await
        }
    }
}

fn validate_options(options: &Options) -> Result<(), Error> {
    match &options.command {
        None | Some(Command::Text(_)) => Ok(()),
        Some(Command::Photo(args)) => validate_file_inputs(
            &args.files,
            args.file_name.as_deref(),
            args.caption.caption_stdin,
        ),
        Some(Command::Video(args)) => {
            validate_file_inputs(
                &args.files,
                args.file_name.as_deref(),
                args.caption.caption_stdin,
            )?;
            validate_optional_thumb(args.thumb.as_deref())
        }
        Some(Command::Audio(args)) => {
            validate_file_inputs(
                &args.files,
                args.file_name.as_deref(),
                args.caption.caption_stdin,
            )?;
            validate_optional_thumb(args.thumb.as_deref())
        }
        Some(Command::Animation(args)) => {
            validate_file_inputs(
                std::slice::from_ref(&args.file),
                args.file_name.as_deref(),
                args.caption.caption_stdin,
            )?;
            validate_optional_thumb(args.thumb.as_deref())
        }
        Some(Command::Voice(args)) => validate_file_inputs(
            std::slice::from_ref(&args.file),
            args.file_name.as_deref(),
            args.caption.caption_stdin,
        ),
        Some(Command::VideoNote(args)) => {
            validate_file_inputs(
                std::slice::from_ref(&args.file),
                args.file_name.as_deref(),
                false,
            )?;
            validate_optional_thumb(args.thumb.as_deref())
        }
        Some(Command::Document(args)) => {
            validate_file_inputs(
                &args.files,
                args.file_name.as_deref(),
                args.caption.caption_stdin,
            )?;
            validate_optional_thumb(args.thumb.as_deref())
        }
        Some(Command::Media(args)) => validate_file_inputs(
            &args.files,
            args.file_name.as_deref(),
            args.caption.caption_stdin,
        ),
    }
}

fn validate_file_inputs(
    files: &[PathBuf],
    file_name: Option<&str>,
    caption_stdin: bool,
) -> Result<(), Error> {
    if file_name.is_some() && files.len() > 1 {
        return Err(Error::FileNameWithMultipleFiles);
    }

    let stdin_count = files.iter().filter(|p| is_stdin_path(p)).count();
    if stdin_count > 1 {
        return Err(Error::MultipleStdinFiles);
    }
    if caption_stdin && stdin_count > 0 {
        return Err(Error::StdinConflict);
    }

    for path in files {
        if !is_stdin_path(path) {
            validate_regular_file(path)?;
        }
    }
    Ok(())
}

fn validate_optional_thumb(thumb: Option<&Path>) -> Result<(), Error> {
    if let Some(path) = thumb {
        validate_regular_file(path)?;
    }
    Ok(())
}

fn validate_regular_file(path: &Path) -> Result<(), Error> {
    let meta = fs::metadata(path)?;
    if meta.is_dir() {
        return Err(Error::IsDirectory(path.to_path_buf()));
    }
    Ok(())
}

fn is_stdin_path(path: &Path) -> bool {
    path.as_os_str() == "-"
}

fn read_stdin_text() -> Result<String, Error> {
    let mut msg = String::new();
    io::stdin().read_to_string(&mut msg)?;
    Ok(msg)
}

fn resolve_caption(args: &CaptionArgs) -> Result<Option<String>, Error> {
    if let Some(caption) = &args.caption {
        Ok(Some(caption.clone()))
    } else if args.caption_stdin {
        Ok(Some(read_stdin_text()?))
    } else {
        Ok(None)
    }
}

fn load_input_file(
    path: &Path,
    file_name: Option<&str>,
    default_stdin_name: &str,
) -> Result<InputFile, Error> {
    if is_stdin_path(path) {
        let mut buf = Vec::new();
        io::stdin().read_to_end(&mut buf)?;
        let name = file_name.unwrap_or(default_stdin_name).to_owned();
        Ok(InputFile::memory(buf).file_name(name))
    } else {
        let mut input = InputFile::file(path);
        if let Some(name) = file_name {
            input = input.file_name(name.to_owned());
        }
        Ok(input)
    }
}

async fn send_text(ctx: SendContext<'_>, msg: String) -> Result<Message, Error> {
    let mut send = ctx.bot.send_message(ctx.chat_id, msg);
    if let Some(mode) = ctx.parse_mode {
        send = send.parse_mode(mode);
    }
    Ok(send.await?)
}

async fn send_video_note(ctx: SendContext<'_>, args: &VideoNoteArgs) -> Result<SendOutput, Error> {
    let file = load_input_file(&args.file, args.file_name.as_deref(), "video_note")?;
    let mut req = ctx.bot.send_video_note(ctx.chat_id, file);
    if let Some(thumb) = &args.thumb {
        req = req.thumb(InputFile::file(thumb));
    }
    let msg = req.await?;
    Ok(SendOutput::Single(Box::new(msg)))
}

async fn send_single_item(
    ctx: SendContext<'_>,
    kind: DetectedMediaKind,
    file: InputFile,
    caption: Option<String>,
    opts: &MediaItemOptions<'_>,
) -> Result<Message, Error> {
    match kind {
        DetectedMediaKind::Photo => {
            let mut req = ctx.bot.send_photo(ctx.chat_id, file);
            if let Some(caption) = caption {
                req = req.caption(caption);
                if let Some(mode) = ctx.parse_mode {
                    req = req.parse_mode(mode);
                }
            }
            if opts.spoiler {
                req = req.has_spoiler(true);
            }
            Ok(req.await?)
        }
        DetectedMediaKind::Video => {
            let mut req = ctx.bot.send_video(ctx.chat_id, file);
            if let Some(caption) = caption {
                req = req.caption(caption);
                if let Some(mode) = ctx.parse_mode {
                    req = req.parse_mode(mode);
                }
            }
            if opts.spoiler {
                req = req.has_spoiler(true);
            }
            if opts.supports_streaming {
                req = req.supports_streaming(true);
            }
            if let Some(thumb) = opts.thumb.clone() {
                req = req.thumb(thumb);
            }
            Ok(req.await?)
        }
        DetectedMediaKind::Animation => {
            let mut req = ctx.bot.send_animation(ctx.chat_id, file);
            if let Some(caption) = caption {
                req = req.caption(caption);
                if let Some(mode) = ctx.parse_mode {
                    req = req.parse_mode(mode);
                }
            }
            if opts.spoiler {
                req = req.has_spoiler(true);
            }
            if let Some(thumb) = opts.thumb.clone() {
                req = req.thumb(thumb);
            }
            Ok(req.await?)
        }
        DetectedMediaKind::Audio => {
            let mut req = ctx.bot.send_audio(ctx.chat_id, file);
            if let Some(caption) = caption {
                req = req.caption(caption);
                if let Some(mode) = ctx.parse_mode {
                    req = req.parse_mode(mode);
                }
            }
            if let Some(performer) = opts.performer {
                req = req.performer(performer.to_owned());
            }
            if let Some(title) = opts.title {
                req = req.title(title.to_owned());
            }
            if let Some(thumb) = opts.thumb.clone() {
                req = req.thumb(thumb);
            }
            Ok(req.await?)
        }
        DetectedMediaKind::Voice => {
            let mut req = ctx.bot.send_voice(ctx.chat_id, file);
            if let Some(caption) = caption {
                req = req.caption(caption);
                if let Some(mode) = ctx.parse_mode {
                    req = req.parse_mode(mode);
                }
            }
            Ok(req.await?)
        }
        DetectedMediaKind::Document => {
            let mut req = ctx.bot.send_document(ctx.chat_id, file);
            if let Some(caption) = caption {
                req = req.caption(caption);
                if let Some(mode) = ctx.parse_mode {
                    req = req.parse_mode(mode);
                }
            }
            if let Some(thumb) = opts.thumb.clone() {
                req = req.thumb(thumb);
            }
            if opts.disable_content_type_detection {
                req = req.disable_content_type_detection(true);
            }
            Ok(req.await?)
        }
    }
}

fn build_input_media(
    kind: DetectedMediaKind,
    file: InputFile,
    caption: Option<String>,
    parse_mode: Option<ParseMode>,
    opts: &MediaItemOptions<'_>,
) -> InputMedia {
    match kind {
        DetectedMediaKind::Photo => {
            let mut item = InputMediaPhoto::new(file);
            if let Some(caption) = caption {
                item = item.caption(caption);
                if let Some(mode) = parse_mode {
                    item = item.parse_mode(mode);
                }
            }
            if opts.spoiler {
                item = item.spoiler();
            }
            InputMedia::Photo(item)
        }
        DetectedMediaKind::Video => {
            let mut item = InputMediaVideo::new(file);
            if let Some(caption) = caption {
                item = item.caption(caption);
                if let Some(mode) = parse_mode {
                    item = item.parse_mode(mode);
                }
            }
            if opts.spoiler {
                item = item.spoiler();
            }
            if opts.supports_streaming {
                item = item.supports_streaming(true);
            }
            if let Some(thumb) = opts.thumb.clone() {
                item = item.thumb(thumb);
            }
            InputMedia::Video(item)
        }
        DetectedMediaKind::Audio => {
            let mut item = InputMediaAudio::new(file);
            if let Some(caption) = caption {
                item = item.caption(caption);
                if let Some(mode) = parse_mode {
                    item = item.parse_mode(mode);
                }
            }
            if let Some(performer) = opts.performer {
                item = item.performer(performer.to_owned());
            }
            if let Some(title) = opts.title {
                item = item.title(title.to_owned());
            }
            if let Some(thumb) = opts.thumb.clone() {
                item = item.thumb(thumb);
            }
            InputMedia::Audio(item)
        }
        DetectedMediaKind::Document => {
            let mut item = InputMediaDocument::new(file);
            if let Some(caption) = caption {
                item = item.caption(caption);
                if let Some(mode) = parse_mode {
                    item = item.parse_mode(mode);
                }
            }
            if let Some(thumb) = opts.thumb.clone() {
                item = item.thumb(thumb);
            }
            if opts.disable_content_type_detection {
                item.disable_content_type_detection = Some(true);
            }
            InputMedia::Document(item)
        }
        DetectedMediaKind::Animation | DetectedMediaKind::Voice => {
            unreachable!("single-only media types cannot appear in multi-item batches")
        }
    }
}

async fn send_media_items(
    ctx: SendContext<'_>,
    files: &[PathBuf],
    kinds: &[DetectedMediaKind],
    file_name: Option<&str>,
    caption_args: &CaptionArgs,
    opts: &MediaItemOptions<'_>,
) -> Result<SendOutput, Error> {
    let mut caption = resolve_caption(caption_args)?;
    let batches = plan_media_batches(kinds);

    let mut messages = Vec::with_capacity(files.len());
    for batch in batches {
        if batch.len() == 1 {
            let idx = batch[0];
            let kind = kinds[idx];
            let file = load_input_file(&files[idx], file_name, kind.default_stdin_name())?;
            let item_caption = caption.take();
            messages.push(send_single_item(ctx, kind, file, item_caption, opts).await?);
        } else {
            let mut media = Vec::with_capacity(batch.len());
            for idx in batch {
                let kind = kinds[idx];
                let file = load_input_file(&files[idx], file_name, kind.default_stdin_name())?;
                let item_caption = caption.take();
                media.push(build_input_media(
                    kind,
                    file,
                    item_caption,
                    ctx.parse_mode,
                    opts,
                ));
            }
            messages.extend(ctx.bot.send_media_group(ctx.chat_id, media).await?);
        }
    }

    if files.len() == 1 {
        Ok(SendOutput::Single(Box::new(
            messages
                .into_iter()
                .next()
                .expect("single file produces one message"),
        )))
    } else {
        Ok(SendOutput::Multiple(messages))
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum DetectedMediaKind {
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

    fn default_stdin_name(self) -> &'static str {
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

fn detect_media_kind(path: &Path, file_name_override: Option<&str>) -> DetectedMediaKind {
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

fn plan_media_batches(kinds: &[DetectedMediaKind]) -> Vec<Vec<usize>> {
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

#[derive(Debug)]
enum SendOutput {
    Single(Box<Message>),
    Multiple(Vec<Message>),
}

fn format_output(output: &SendOutput) -> Result<String, Error> {
    match output {
        SendOutput::Single(msg) => Ok(serde_json::to_string_pretty(msg)?),
        SendOutput::Multiple(msgs) => Ok(serde_json::to_string_pretty(msgs)?),
    }
}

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
    fn parse_mode(self) -> Option<ParseMode> {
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

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("missing required --chat-id")]
    MissingChatId,
    #[error("cannot read both file and caption from stdin")]
    StdinConflict,
    #[error("cannot read multiple files from stdin")]
    MultipleStdinFiles,
    #[error("--file-name cannot be used with multiple files")]
    FileNameWithMultipleFiles,
    #[error("path `{}` is a directory", .0.display())]
    IsDirectory(PathBuf),
    #[error("request error: {0}")]
    RequestError(#[from] teloxide::RequestError),
    #[error("serde error: {0}")]
    SerdeError(#[from] serde_json::Error),
    #[error("io error: {0}")]
    IoError(#[from] io::Error),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time went backwards")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "tg-send-test-{name}-{}-{nanos}",
            std::process::id()
        ))
    }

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

    #[test]
    fn validate_file_input_errors() {
        let err = validate_file_inputs(&[PathBuf::from("-")], None, true).unwrap_err();
        assert!(matches!(err, Error::StdinConflict));

        let err = validate_file_inputs(&[PathBuf::from("-"), PathBuf::from("-")], None, false)
            .unwrap_err();
        assert!(matches!(err, Error::MultipleStdinFiles));

        let err = validate_file_inputs(
            &[PathBuf::from("a.bin"), PathBuf::from("b.bin")],
            Some("custom.bin"),
            false,
        )
        .unwrap_err();
        assert!(matches!(err, Error::FileNameWithMultipleFiles));

        let missing = unique_temp_path("missing");
        let err = validate_file_inputs(&[missing], None, false).unwrap_err();
        assert!(matches!(err, Error::IoError(_)));

        let dir = unique_temp_path("dir");
        fs::create_dir(&dir).unwrap();
        let err = validate_file_inputs(std::slice::from_ref(&dir), None, false).unwrap_err();
        fs::remove_dir(&dir).unwrap();
        assert!(matches!(err, Error::IsDirectory(_)));
    }

    #[test]
    fn detect_media_kind_extensions() {
        assert_eq!(
            detect_media_kind(Path::new("pic.JPG"), None),
            DetectedMediaKind::Photo
        );
        assert_eq!(
            detect_media_kind(Path::new("pic.jpeg"), None),
            DetectedMediaKind::Photo
        );
        assert_eq!(
            detect_media_kind(Path::new("pic.png"), None),
            DetectedMediaKind::Photo
        );
        assert_eq!(
            detect_media_kind(Path::new("pic.webp"), None),
            DetectedMediaKind::Photo
        );

        assert_eq!(
            detect_media_kind(Path::new("anim.GIF"), None),
            DetectedMediaKind::Animation
        );

        assert_eq!(
            detect_media_kind(Path::new("vid.mp4"), None),
            DetectedMediaKind::Video
        );
        assert_eq!(
            detect_media_kind(Path::new("vid.m4v"), None),
            DetectedMediaKind::Video
        );
        assert_eq!(
            detect_media_kind(Path::new("vid.mov"), None),
            DetectedMediaKind::Video
        );
        assert_eq!(
            detect_media_kind(Path::new("vid.WEBM"), None),
            DetectedMediaKind::Video
        );

        assert_eq!(
            detect_media_kind(Path::new("song.mp3"), None),
            DetectedMediaKind::Audio
        );
        assert_eq!(
            detect_media_kind(Path::new("song.m4a"), None),
            DetectedMediaKind::Audio
        );
        assert_eq!(
            detect_media_kind(Path::new("song.flac"), None),
            DetectedMediaKind::Audio
        );
        assert_eq!(
            detect_media_kind(Path::new("song.wav"), None),
            DetectedMediaKind::Audio
        );
        assert_eq!(
            detect_media_kind(Path::new("song.aac"), None),
            DetectedMediaKind::Audio
        );

        assert_eq!(
            detect_media_kind(Path::new("msg.ogg"), None),
            DetectedMediaKind::Voice
        );
        assert_eq!(
            detect_media_kind(Path::new("msg.oga"), None),
            DetectedMediaKind::Voice
        );
        assert_eq!(
            detect_media_kind(Path::new("msg.OPUS"), None),
            DetectedMediaKind::Voice
        );

        assert_eq!(
            detect_media_kind(Path::new("doc.pdf"), None),
            DetectedMediaKind::Document
        );
        assert_eq!(
            detect_media_kind(Path::new("archive.tar.gz"), None),
            DetectedMediaKind::Document
        );
        assert_eq!(
            detect_media_kind(Path::new("README"), None),
            DetectedMediaKind::Document
        );

        assert_eq!(
            detect_media_kind(Path::new("-"), None),
            DetectedMediaKind::Document
        );
        assert_eq!(
            detect_media_kind(Path::new("-"), Some("image.png")),
            DetectedMediaKind::Photo
        );
        assert_eq!(
            detect_media_kind(Path::new("-"), Some("voice.ogg")),
            DetectedMediaKind::Voice
        );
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
