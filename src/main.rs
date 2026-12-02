use std::process::exit;

use clap::Parser;

mod cli;
mod error;
mod input;
mod media;
mod sender;

#[tokio::main]
async fn main() {
    run().await;
}

async fn run() {
    pretty_env_logger::init();
    let options = cli::Options::parse();
    let silent = options.silent;

    match sender::dispatch(options)
        .await
        .and_then(|o| sender::format_output(&o))
    {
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
