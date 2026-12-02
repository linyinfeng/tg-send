use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use teloxide::types::InputFile;

use crate::{
    cli::{CaptionArgs, Command, Options},
    error::Error,
};

pub fn validate_options(options: &Options) -> Result<(), Error> {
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

pub fn is_stdin_path(path: &Path) -> bool {
    path.as_os_str() == "-"
}

pub fn read_stdin_text() -> Result<String, Error> {
    let mut msg = String::new();
    io::stdin().read_to_string(&mut msg)?;
    Ok(msg)
}

pub fn resolve_caption(args: &CaptionArgs) -> Result<Option<String>, Error> {
    if let Some(caption) = &args.caption {
        Ok(Some(caption.clone()))
    } else if args.caption_stdin {
        Ok(Some(read_stdin_text()?))
    } else {
        Ok(None)
    }
}

pub fn load_input_file(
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
        assert!(matches!(err, Error::Io(_)));

        let dir = unique_temp_path("dir");
        fs::create_dir(&dir).unwrap();
        let err = validate_file_inputs(std::slice::from_ref(&dir), None, false).unwrap_err();
        fs::remove_dir(&dir).unwrap();
        assert!(matches!(err, Error::IsDirectory(_)));
    }
}
