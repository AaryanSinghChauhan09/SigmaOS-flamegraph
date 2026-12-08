#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-flame — folded-stack → SVG flamegraph CLI.
//!
//! Usage:
//!   sigmaos-flame <collapsed.txt> [out.svg] [title]
//!   sigmaos-flame top <collapsed.txt> [n]
//!   sigmaos-flame stats <collapsed.txt>

use flamegraph as lib;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: sigmaos-flame <file.svg-input> [out.svg] [title] | top <file> [n] | stats <file>");
        return ExitCode::from(2);
    }
    let cmd = args[1].as_str();
    if cmd == "top" || cmd == "stats" {
        let text = match std::fs::read_to_string(&args[2]) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("{}: {e}", args[2]);
                return ExitCode::FAILURE;
            }
        };
        let stacks = lib::parse(&text);
        if cmd == "stats" {
            println!(
                "{} stack(s), {} total samples",
                stacks.len(),
                lib::total(&stacks)
            );
            let roots = lib::build(&stacks);
            let maxd = roots
                .iter()
                .map(|f| {
                    fn d(f: &lib::Frame) -> usize {
                        f.children.iter().map(d).max().unwrap_or(0) + 1
                    }
                    d(f)
                })
                .max()
                .unwrap_or(0);
            println!("max depth: {maxd}");
            return ExitCode::SUCCESS;
        }
        let n: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(15);
        for (name, v) in lib::top_frames(&stacks, n) {
            println!("{v:>10} {name}");
        }
        return ExitCode::SUCCESS;
    }
    // default: <collapsed.txt> [out.svg] [title]
    let input = &args[1];
    let text = match std::fs::read_to_string(input) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{input}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let stacks = lib::parse(&text);
    if stacks.is_empty() {
        eprintln!("no folded stacks parsed");
        return ExitCode::FAILURE;
    }
    let title = args.get(3).cloned().unwrap_or_else(|| input.clone());
    let svg = lib::render_svg(&stacks, &title);
    let out = args
        .get(2)
        .cloned()
        .unwrap_or_else(|| "flamegraph.svg".into());
    match std::fs::write(&out, svg) {
        Ok(()) => {
            println!("wrote {out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{out}: {e}");
            ExitCode::FAILURE
        }
    }
}
