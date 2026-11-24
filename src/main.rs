mod machine;

use anyhow::{Ok, bail};
use clap::Parser;
use machine::Machine;
use std::{io::Write, path::PathBuf};

const RAM_BASE: usize = 0x8000_0000;
const RAM_SIZE: usize = 0x0800_0000;
const FDT_ADDRESS: usize = 0x87f0_0000;
const OPEN_SBI_BANNER_MARKER: &[u8] = b"uart8250\r\n";

#[derive(Parser)]
#[command(version, about, long_about=None)]
struct Cli {
    /// program file
    #[arg(value_name = "FILE")]
    path: PathBuf,
    /// Boot an OpenSBI generic fw_jump image and stop after its platform banner
    #[arg(long)]
    opensbi: bool,
    /// Maximum instructions to execute while waiting for the OpenSBI banner
    #[arg(long)]
    max_instructions: Option<usize>,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let bin = std::fs::read(cli.path)?;
    if cli.opensbi {
        let max_instructions = cli.max_instructions.unwrap_or(10_000_000);
        let firmware_end = RAM_BASE
            .checked_add(bin.len())
            .ok_or_else(|| anyhow::anyhow!("firmware image size overflows the address space"))?;
        if firmware_end > FDT_ADDRESS {
            bail!("firmware image overlaps the configured FDT address");
        }
        let mut machine = Machine::with_ram(RAM_SIZE, RAM_BASE, RAM_BASE);
        machine.load_bin(RAM_BASE, &bin)?;
        let fdt = Machine::boot_fdt(RAM_BASE as u64, RAM_SIZE as u64);
        machine.load_bin(FDT_ADDRESS, &fdt)?;
        machine.set_boot_registers(0, FDT_ADDRESS as u64);

        let steps = machine.run_until_uart_output(OPEN_SBI_BANNER_MARKER, max_instructions)?;
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(machine.uart_output())?;
        stdout.flush()?;
        let Some(steps) = steps else {
            machine.debug_boot_state();
            bail!(
                "OpenSBI did not print its platform banner within {max_instructions} instructions"
            );
        };
        eprintln!("OpenSBI platform banner reached after {steps} instructions");
        return Ok(());
    }

    if cli.max_instructions.is_some() {
        bail!("--max-instructions requires --opensbi");
    }

    let mut machine = Machine::new(2 << 20);
    machine.load_bin(0, &bin)?;
    machine.run()?;
    machine.debug();
    Ok(())
}
