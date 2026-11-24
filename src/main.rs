mod machine;

use anyhow::{Ok, bail};
use clap::Parser;
use machine::Machine;
use std::{
    io::{IsTerminal, Read, Write},
    path::PathBuf,
    sync::mpsc::{self, TryRecvError},
    thread,
};

const RAM_BASE: usize = 0x8000_0000;
const RAM_SIZE: usize = 0x0800_0000;
const FDT_ADDRESS: usize = 0x87f0_0000;
const KERNEL_ADDRESS: usize = 0x8020_0000;
const INITRAMFS_ADDRESS: usize = 0x8400_0000;
const OPEN_SBI_BANNER_MARKER: &[u8] = b"uart8250\r\n";
const LINUX_BOOTARGS: &str = "console=ttyS0,115200 earlycon=sbi init=/init";

#[derive(Parser)]
#[command(version, about, long_about=None)]
struct Cli {
    /// OpenSBI fw_jump image (or a raw program when --opensbi is omitted)
    #[arg(value_name = "FILE")]
    path: PathBuf,
    /// Boot an OpenSBI fw_jump image
    #[arg(long)]
    opensbi: bool,
    /// Boot this Linux Image through the OpenSBI image
    #[arg(long, requires = "opensbi")]
    linux_kernel: Option<PathBuf>,
    /// Initramfs CPIO archive to load with --linux-kernel
    #[arg(long, requires = "linux_kernel")]
    initramfs: Option<PathBuf>,
    /// Maximum instructions to execute while booting OpenSBI or Linux
    #[arg(long)]
    max_instructions: Option<usize>,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let bin = std::fs::read(cli.path)?;
    if cli.opensbi {
        let firmware_end = RAM_BASE
            .checked_add(bin.len())
            .ok_or_else(|| anyhow::anyhow!("firmware image size overflows the address space"))?;
        if cli.linux_kernel.is_some() && firmware_end > KERNEL_ADDRESS {
            bail!("firmware image overlaps the configured kernel address");
        }
        if firmware_end > FDT_ADDRESS {
            bail!("firmware image overlaps the configured FDT address");
        }
        let mut machine = Machine::with_ram(RAM_SIZE, RAM_BASE, RAM_BASE);
        machine.load_bin(RAM_BASE, &bin)?;

        if let Some(kernel_path) = cli.linux_kernel {
            let kernel = std::fs::read(kernel_path)?;
            let initramfs_path = cli
                .initramfs
                .ok_or_else(|| anyhow::anyhow!("--initramfs is required with --linux-kernel"))?;
            let initramfs = std::fs::read(initramfs_path)?;
            let kernel_end = KERNEL_ADDRESS
                .checked_add(kernel.len())
                .ok_or_else(|| anyhow::anyhow!("kernel image size overflows the address space"))?;
            if kernel_end > INITRAMFS_ADDRESS {
                bail!("kernel image overlaps the configured initramfs address");
            }
            let initramfs_end = INITRAMFS_ADDRESS
                .checked_add(initramfs.len())
                .ok_or_else(|| anyhow::anyhow!("initramfs size overflows the address space"))?;
            if initramfs_end > FDT_ADDRESS {
                bail!("initramfs overlaps the configured FDT address");
            }
            let ram_end = RAM_BASE
                .checked_add(RAM_SIZE)
                .ok_or_else(|| anyhow::anyhow!("RAM size overflows the address space"))?;
            if FDT_ADDRESS >= ram_end {
                bail!("FDT address is outside configured RAM");
            }
            machine.load_bin(KERNEL_ADDRESS, &kernel)?;
            machine.load_bin(INITRAMFS_ADDRESS, &initramfs)?;
            let fdt = Machine::linux_boot_fdt(
                RAM_BASE as u64,
                RAM_SIZE as u64,
                LINUX_BOOTARGS,
                (INITRAMFS_ADDRESS as u64, initramfs_end as u64),
            );
            machine.load_bin(FDT_ADDRESS, &fdt)?;
            machine.set_boot_registers(0, FDT_ADDRESS as u64);
            return run_linux(machine, cli.max_instructions);
        }

        if cli.initramfs.is_some() {
            bail!("--initramfs requires --linux-kernel");
        }
        let fdt = Machine::boot_fdt(RAM_BASE as u64, RAM_SIZE as u64);
        machine.load_bin(FDT_ADDRESS, &fdt)?;
        machine.set_boot_registers(0, FDT_ADDRESS as u64);

        let steps = machine.run_until_uart_output(
            OPEN_SBI_BANNER_MARKER,
            cli.max_instructions.unwrap_or(10_000_000),
        )?;
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(machine.uart_output())?;
        stdout.flush()?;
        let Some(steps) = steps else {
            machine.debug_boot_state();
            let max_instructions = cli.max_instructions.unwrap_or(10_000_000);
            bail!(
                "OpenSBI did not print its platform banner within {max_instructions} instructions"
            );
        };
        eprintln!("OpenSBI platform banner reached after {steps} instructions");
        return Ok(());
    }

    if cli.max_instructions.is_some() || cli.initramfs.is_some() {
        bail!("--max-instructions and --initramfs require --opensbi");
    }

    let mut machine = Machine::new(2 << 20);
    machine.load_bin(0, &bin)?;
    machine.run()?;
    machine.debug();
    Ok(())
}

fn run_linux(mut machine: Machine, max_instructions: Option<usize>) -> anyhow::Result<()> {
    let stdin = std::io::stdin();
    let exit_on_eof = stdin.is_terminal();
    let (sender, receiver) = mpsc::sync_channel::<std::io::Result<Option<u8>>>(64);
    thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut input = stdin.lock();
        let mut byte = [0];
        loop {
            let result: std::io::Result<Option<u8>> = match input.read(&mut byte) {
                std::result::Result::Ok(0) => std::result::Result::Ok(None),
                std::result::Result::Ok(_) => std::result::Result::Ok(Some(byte[0])),
                Err(error) => std::result::Result::Err(error),
            };
            let done = result.is_err() || result.as_ref().is_ok_and(Option::is_none);
            if sender.send(result).is_err() || done {
                break;
            }
        }
    });

    let mut stdout = std::io::stdout().lock();
    let mut output_offset = 0;
    for _ in 0..max_instructions.unwrap_or(usize::MAX) {
        loop {
            match receiver.try_recv() {
                std::result::Result::Ok(std::result::Result::Ok(Some(byte))) => {
                    machine.uart_receive_byte(byte)
                }
                std::result::Result::Ok(std::result::Result::Ok(None)) if exit_on_eof => {
                    return Ok(());
                }
                std::result::Result::Ok(std::result::Result::Ok(None)) => break,
                std::result::Result::Ok(Err(error)) => return Err(error.into()),
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        if matches!(machine.step()?, machine::RetCode::Halt) {
            break;
        }
        let output = machine.uart_output();
        if output.len() > output_offset {
            stdout.write_all(&output[output_offset..])?;
            stdout.flush()?;
            output_offset = output.len();
        }
    }
    Ok(())
}
