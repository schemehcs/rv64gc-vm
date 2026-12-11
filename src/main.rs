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
    let mut machine = Machine::with_memory_capacity(2 << 20);
    machine.load_bin(0, &bin).unwrap();
    machine.run();
    machine.debug();
}

#[cfg(test)]
mod tests {
    use softfloat_pure::*;

    #[test]
    fn playground() {
        let mut fpu = FPU::default();
        let a = float32_t::from_bits(1233);
        let b = float32_t::from_bits(1233);
        let res = fpu.add(a, b, RoundingMode::RtzTowardZero);
        println!("{}", res.to_bits());
    }
}
