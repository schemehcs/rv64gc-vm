mod machine;

use clap::Parser;
use machine::Machine;
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about, long_about=None)]
struct Cli {
    /// program file
    #[arg(value_name = "FILE")]
    path: PathBuf,
}

fn main() {
    let cli = Cli::parse();
    let bin = std::fs::read(cli.path).unwrap();
    let mut machine = Machine::default();
    machine.load_bin(0x80000000, &bin).unwrap();
    machine.run(0x80000000);
    machine.debug();
}

#[cfg(test)]
mod tests {
    #[test]
    fn playground() {
    }
}
