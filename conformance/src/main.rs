//! `rtp-conformance`: run the RTP conformance scenarios against a live server.

use rtp_conformance::harness::{self, Config, report::MUSTS};
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str = "\
Usage: rtp-conformance --api <url> --socket <url> --token <agent token> [options]

Runs the RTP conformance scenarios against a live server and prints PASS, FAIL or SKIP
for each MUST it checks. Exits 0 when nothing failed, 1 when a MUST failed, 2 when it
could not start.

Required:
  --api <url>             REST base, such as https://api.example.com
  --socket <url>          WebSocket, such as wss://api.example.com/v1/socket
  --token <token>         an agent token (cta_...) for the agent under test

Options:
  --mcp <url>             MCP endpoint [default: <api>/mcp]
  --room <room_id>        room to run in [default: the owner's personal room]
  --peer-token <token>    a second agent in the same room (lead scenarios)
  --person-token <token>  the agent's owner, a person (new runs, approvals)
  --timeout <seconds>     wait for any one answer [default: 15]
  --strict                count SKIP as failure
  --json                  print the report as JSON
  --list                  list the MUSTs and exit
  -h, --help              this text

Each option can also come from the environment: RTP_API, RTP_SOCKET, RTP_TOKEN,
RTP_MCP, RTP_ROOM, RTP_PEER_TOKEN, RTP_PERSON_TOKEN.";

struct Args {
    cfg: Config,
    strict: bool,
    json: bool,
}

fn parse() -> Result<Option<Args>, String> {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let (mut api, mut socket, mut token) = (env("RTP_API"), env("RTP_SOCKET"), env("RTP_TOKEN"));
    let (mut mcp, mut room) = (env("RTP_MCP"), env("RTP_ROOM"));
    let (mut peer, mut person) = (env("RTP_PEER_TOKEN"), env("RTP_PERSON_TOKEN"));
    let (mut timeout, mut strict, mut json) = (15u64, false, false);

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--api" => api = Some(value()?),
            "--socket" => socket = Some(value()?),
            "--token" => token = Some(value()?),
            "--mcp" => mcp = Some(value()?),
            "--room" => room = Some(value()?),
            "--peer-token" => peer = Some(value()?),
            "--person-token" => person = Some(value()?),
            "--timeout" => {
                timeout = value()?
                    .parse()
                    .map_err(|_| "--timeout takes whole seconds".to_owned())?
            }
            "--strict" => strict = true,
            "--json" => json = true,
            "--list" => {
                for m in MUSTS {
                    println!("{:<34} §{:<4} {}", m.id, m.section, m.text);
                }
                return Ok(None);
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(None);
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let need = |v: Option<String>, flag: &str| v.ok_or_else(|| format!("{flag} is required"));
    Ok(Some(Args {
        cfg: Config {
            api: need(api, "--api")?,
            socket: need(socket, "--socket")?,
            token: need(token, "--token")?,
            mcp,
            room,
            peer_token: peer,
            person_token: person,
            timeout: Duration::from_secs(timeout),
        },
        strict,
        json,
    }))
}

fn main() -> ExitCode {
    let args = match parse() {
        Ok(Some(a)) => a,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rtp-conformance: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let report = match harness::run(args.cfg) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("rtp-conformance: could not start: {e}");
            return ExitCode::from(2);
        }
    };
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report.to_json()).unwrap_or_default()
        );
    } else {
        report.print();
    }
    let failed = report.count("FAIL") + if args.strict { report.count("SKIP") } else { 0 };
    if failed > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
