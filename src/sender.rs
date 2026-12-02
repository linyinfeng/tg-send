use std::path::PathBuf;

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

use crate::{
    cli::{CaptionArgs, Command, Options, VideoNoteArgs},
    error::Error,
    input::{load_input_file, read_stdin_text, resolve_caption, validate_options},
    media::{detect_media_kind, plan_media_batches, DetectedMediaKind},
};

#[derive(Debug)]
pub enum SendOutput {
    Single(Box<Message>),
    Multiple(Vec<Message>),
}

pub fn format_output(output: &SendOutput) -> Result<String, Error> {
    match output {
        SendOutput::Single(msg) => Ok(serde_json::to_string_pretty(msg)?),
        SendOutput::Multiple(msgs) => Ok(serde_json::to_string_pretty(msgs)?),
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

pub async fn dispatch(options: Options) -> Result<SendOutput, Error> {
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
