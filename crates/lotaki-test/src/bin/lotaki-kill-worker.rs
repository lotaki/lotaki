//! Standalone writer worker spawned by `lotaki_test::rig::run_kill_loop`.

use lotaki_store::{
    Change, Disk, Expect, Kind, Lane, LaneOptions, OsDisk, Save, Store, Table, Transaction, Value,
};
use lotaki_test::model::SplitMix64;
use lotaki_test::store::{Simple, records};
use std::env;
use std::error::Error;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

const TENANT: u64 = 1;

struct Args {
    dir: PathBuf,
    ack_file: PathBuf,
    seed: u64,
    include_soon: bool,
    max_ops: Option<u64>,
}

fn next_val(it: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    it.next().ok_or_else(|| format!("missing value for {flag}"))
}

fn parse_args() -> Result<Args, Box<dyn Error>> {
    let mut dir = None;
    let mut ack_file = None;
    let mut seed = None;
    let mut include_soon = None;
    let mut max_ops = None;

    let mut it = env::args().skip(1);
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--dir" => dir = Some(PathBuf::from(next_val(&mut it, &flag)?)),
            "--ack-file" => ack_file = Some(PathBuf::from(next_val(&mut it, &flag)?)),
            "--seed" => seed = Some(next_val(&mut it, &flag)?.parse()?),
            "--include-soon" => include_soon = Some(next_val(&mut it, &flag)?.parse()?),
            "--max-ops" => max_ops = Some(next_val(&mut it, &flag)?.parse()?),
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }

    Ok(Args {
        dir: dir.ok_or("missing --dir")?,
        ack_file: ack_file.ok_or("missing --ack-file")?,
        seed: seed.ok_or("missing --seed")?,
        include_soon: include_soon.ok_or("missing --include-soon")?,
        max_ops,
    })
}

fn run() -> Result<(), Box<dyn Error>> {
    let args = parse_args()?;
    let mut ack = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&args.ack_file)?;

    let disk: Arc<dyn Disk> = Arc::new(OsDisk::new());
    let reader = Arc::new(Simple);
    let opts = LaneOptions {
        spare_bytes: 0,
        ..LaneOptions::default()
    };
    let lane = if disk.exists(&args.dir).expect("check worker dir") {
        Lane::open(&args.dir, opts, disk, reader)?
    } else {
        Lane::create(&args.dir, opts, disk, reader)?
    };

    let mut rng = SplitMix64::new(args.seed);
    let mut op_idx = 0_u64;
    loop {
        if args.max_ops == Some(op_idx) {
            break;
        }
        let lsn = lane.next();
        let key = format!("k_{:016x}", rng.next_u64()).into_bytes();
        let payload = format!("v_{:016x}_{op_idx}", rng.next_u64()).into_bytes();
        let changes = vec![Change::Put {
            table: Table::Row,
            key,
            expect: Expect::Any,
            value: Value {
                kind: Kind::Ordinary,
                lsn,
                older: None,
                contents: payload,
            },
        }];
        let tx = Transaction {
            lsn,
            tenants: vec![TENANT],
            records: records(&[TENANT], &changes),
            changes,
        };
        let (save, tag) = if args.include_soon && !op_idx.is_multiple_of(2) {
            (Save::Soon, 'S')
        } else {
            (Save::Disk, 'D')
        };
        lane.write(&[tx], save).expect("worker write");
        let line = format!("{tag} {}\n", lsn.0);
        ack.write_all(line.as_bytes()).expect("worker ack write");
        op_idx += 1;
    }

    lane.close().expect("worker lane close");
    Ok(())
}

fn main() -> ExitCode {
    if run().is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
