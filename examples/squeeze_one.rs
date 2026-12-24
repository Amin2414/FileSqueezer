#[allow(dead_code)]
#[path = "../src/i18n.rs"]
mod i18n;
#[path = "../src/squeeze.rs"]
mod squeeze;

use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: squeeze_one <input> [output_dir] [target_mb]");
        return;
    }
    let input = std::path::PathBuf::from(&args[0]);
    let output_dir = args.get(1).map(std::path::PathBuf::from);
    let target_mb = args
        .get(2)
        .and_then(|value| value.parse().ok())
        .unwrap_or(squeeze::DEFAULT_TARGET_MB);
    let started = Instant::now();
    match squeeze::squeeze_file(
        &input,
        output_dir.as_deref(),
        &squeeze::Options {
            target_mb,
            ..squeeze::Options::default()
        },
    ) {
        Ok(report) => {
            println!("{}", report.summary());
            println!("output: {}", report.output.display());
            println!("elapsed: {:.1}s", started.elapsed().as_secs_f64());
        }
        Err(error) => eprintln!("error: {error}"),
    }
}
