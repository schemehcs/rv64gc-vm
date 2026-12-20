mod machine;

use clap::Parser;
use machine::Machine;
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about, long_about=None)]
struct Cli {
    /// opensbi file
    #[arg(short, long, value_name = "opensbi")]
    opensbi: PathBuf,
    /// image file
    #[arg(short, long, value_name = "image")]
    image: PathBuf,
    /// dtb file
    #[arg(short, long, value_name = "image")]
    dtb: PathBuf,
}

fn main() {
    let cli = Cli::parse();
    let mut machine = Machine::default();
    let opensbi = std::fs::read(cli.opensbi).unwrap();
    machine.load_bin(0x80000000, &opensbi).unwrap();
    let image = std::fs::read(cli.image).unwrap();
    machine.load_bin(0x80200000, &image).unwrap();
    let dtb = std::fs::read(cli.dtb).unwrap();
    machine.load_bin(0x82200000, &dtb).unwrap();
    machine.run(0x80000000);

    machine.debug();
}

#[cfg(test)]
mod tests {
    #[test]
    fn playground() {}
}
