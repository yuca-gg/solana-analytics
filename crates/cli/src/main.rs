//! Finds the atomic arbitrages in a Solana transaction, a block, or a saved RPC answer.

mod answer;
mod report;
mod rpc;

use std::{env, fs, path::Path, process::ExitCode};

use rpc::{Request, RpcError};

const HELP: &str = "\
Finds the atomic arbitrages in a Solana transaction or block.

Usage: solana-arbs [--rpc URL] <SIGNATURE | SLOT | FILE>

  SIGNATURE  a confirmed transaction
  SLOT       every transaction of a block
  FILE       a saved getTransaction or getBlock answer (encoding \"json\"); needs no network

  --rpc URL  the Solana RPC to ask. Default: $SOLANA_RPC_URL, or the public mainnet RPC,
             which needs no key but limits how often you can ask
  -h, --help this text";

const PUBLIC_RPC: &str = "https://api.mainnet-beta.solana.com";

#[derive(Debug, thiserror::Error)]
enum CliError {
    #[error("{0}\n\n{HELP}")]
    Usage(String),
    #[error(
        "\"{0}\" is not a transaction signature, a slot or a file. A signature is 64 bytes in base58, 86 to 88 characters"
    )]
    BadTarget(String),
    #[error("cannot read {path}: {source}")]
    File {
        path: String,
        source: std::io::Error,
    },
    #[error(transparent)]
    Rpc(#[from] RpcError),
    #[error("cannot read the RPC answer: {0}")]
    Answer(#[from] answer::AnswerError),
}

#[tokio::main]
async fn main() -> ExitCode {
    match run(env::args().skip(1).collect()).await {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: Vec<String>) -> Result<String, CliError> {
    let (mut target, mut url) = (None, None);
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(HELP.to_owned()),
            "--rpc" => {
                let value = args.next();
                url = Some(value.ok_or_else(|| CliError::Usage("--rpc needs a URL".into()))?);
            }
            flag if flag.starts_with('-') => {
                return Err(CliError::Usage(format!("unknown option {flag}")));
            }
            _ if target.is_some() => {
                return Err(CliError::Usage("give one signature, slot or file".into()));
            }
            _ => target = Some(arg),
        }
    }
    let target = target.ok_or_else(|| CliError::Usage("nothing to look at".into()))?;

    let text = if Path::new(&target).is_file() {
        fs::read_to_string(&target).map_err(|source| CliError::File {
            path: target.clone(),
            source,
        })?
    } else {
        let request = if let Ok(slot) = target.parse() {
            Request::Block(slot)
        } else if answer::base58(&target).is_some_and(|bytes| bytes.len() == 64) {
            Request::Transaction(&target)
        } else {
            return Err(CliError::BadTarget(target));
        };
        let url = url
            .or_else(|| env::var("SOLANA_RPC_URL").ok())
            .unwrap_or_else(|| PUBLIC_RPC.to_owned());
        rpc::fetch(&url, &request).await?
    };
    let result = rpc::result(&text)?;
    Ok(match result["transactions"].as_array() {
        Some(txs) => {
            let txs = txs
                .iter()
                .map(answer::Transaction::read)
                .collect::<Result<Vec<_>, _>>()?;
            report::block(&txs)
        }
        None => report::transaction(&answer::Transaction::read(&result)?),
    })
}
