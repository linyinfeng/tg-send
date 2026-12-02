# tg-send

A simple CLI for sending Telegram messages, media, and arbitrary files.

## Authentication

Set the bot token via the `TELOXIDE_TOKEN` environment variable:

```bash
export TELOXIDE_TOKEN="<bot-token>"
```

## Global Options

- `-c, --chat-id <CHAT_ID>`: Target chat ID (required)
- `-m, --message-type <MESSAGE_TYPE>`: Text / caption formatting mode: `plain-text` (default), `markdown` (`MarkdownV2`), or `html`
- `-s, --silent`: Suppress stdout/stderr output

Global options can appear before or after a subcommand.

## Usage

### Text Messages

When no subcommand is given, `tg-send` reads the message text from `stdin` (preserving legacy behavior):

```bash
echo "Hello, Telegram" | tg-send -c 123456789
echo "*Bold* _italic_" | tg-send -c 123456789 -m markdown
```

You can also use the `text` subcommand with an inline message or `stdin` (`-` or omitted):

```bash
tg-send -c 123456789 text "Hello, Telegram"
echo "Hello from stdin" | tg-send -c 123456789 text
```

### Media Subcommands

Send specific media types:

- `photo <FILES>...` (`--spoiler`, `--caption`, `--caption-stdin`, `--file-name`)
- `video <FILES>...` (`--spoiler`, `--supports-streaming`, `--thumb`, `--caption`, `--caption-stdin`, `--file-name`)
- `audio <FILES>...` (`--performer`, `--title`, `--thumb`, `--caption`, `--caption-stdin`, `--file-name`)
- `animation <FILE>` (`--spoiler`, `--thumb`, `--caption`, `--caption-stdin`, `--file-name`)
- `voice <FILE>` (`--caption`, `--caption-stdin`, `--file-name`)
- `video-note <FILE>` (`--thumb`, `--file-name`)
- `media <FILES>...` (`--spoiler`, `--caption`, `--caption-stdin`, `--file-name`) — auto-detects type by extension (`.jpg`/`.jpeg`/`.png`/`.webp`, `.gif`, `.mp4`/`.m4v`/`.mov`/`.webm`, `.mp3`/`.m4a`/`.flac`/`.wav`/`.aac`, `.ogg`/`.oga`/`.opus`, fallback to document) and groups compatible consecutive items into albums.

Examples:

```bash
tg-send -c 123456789 photo image.jpg --caption "Photo caption"
tg-send -c 123456789 photo a.jpg b.png --spoiler
tg-send -c 123456789 video clip.mp4 --supports-streaming --thumb thumb.jpg
tg-send -c 123456789 audio song.mp3 --performer "Artist" --title "Track"
tg-send -c 123456789 media a.jpg b.mp4 c.pdf --caption "Mixed items"
```

### Arbitrary Files (`document` / `file`)

Send one or more arbitrary files as Telegram documents (`file` is an alias for `document`):

```bash
tg-send -c 123456789 document report.pdf --caption "Monthly report"
tg-send -c 123456789 file archive.tar.gz notes.txt
tg-send -c 123456789 file payload.bin --disable-content-type-detection
```

### Multiple Files, Captions, and `stdin` Input

- Passing 2 or more files to `photo`, `video`, `audio`, `document`/`file`, or compatible items to `media` sends them as Telegram media groups (albums of up to 10 items per group).
- Use `--caption <TEXT>` or `--caption-stdin` to attach a caption (to the first item when sending multiple files). Caption formatting respects `-m`/`--message-type`.
- Pass `-` as the file path to read file bytes from `stdin`, optionally paired with `--file-name` (required for extension-based auto-detection in `media`):

```bash
cat photo.png | tg-send -c 123456789 photo - --file-name photo.png --caption "From stdin"
tar czf - ./dir | tg-send -c 123456789 file - --file-name backup.tar.gz
```
