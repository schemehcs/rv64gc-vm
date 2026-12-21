# rv64gc-vm

A work-in-progress RISC-V 64-bit machine emulator written in Rust. The project is
for experimenting with instruction decoding and execution, memory-mapped
devices, and booting OpenSBI. It is not yet a complete or ISA-compliant RV64GC
emulator.

## Current functionality

- Implements a growing subset of RV64 integer, compressed, multiply/divide,
  atomic, floating-point, CSR, and privileged instructions.
- Routes memory accesses through a bus with RAM, a 16550-style UART, and a
  CLINT-compatible device.
- Runs an OpenSBI `fw_jump` image and can print its banner through the emulated
  UART.
- Includes an example device tree at [`dts/emulator.dts`](dts/emulator.dts).

## Build and test

The emulator requires Rust and Cargo:

```sh
cargo build
cargo test
```

To compile the example device tree, install `dtc` and run:

```sh
just dtc
```

Alternatively, run the command directly:

```sh
dtc -I dts -O dtb -o dts/emulator.dtb dts/emulator.dts
```

## Run

The command-line runner loads OpenSBI, a raw Linux kernel `Image`, and a DTB at
the addresses expected by the bundled `fw_jump` firmware:

```sh
cargo run -- \
  --opensbi opensbi/fw_jump.bin \
  --image image/Image \
  --dtb dts/emulator.dtb
```

OpenSBI is loaded at `0x80000000`, the kernel at `0x80200000`, and the DTB at
`0x82200000`. OpenSBI's `FW_JUMP_ADDR` must be `0x80200000`; it passes the DTB
address to the kernel in `a1`.

For example, when building OpenSBI from its source checkout:

```sh
make PLATFORM=generic \
  FW_JUMP=y \
  FW_JUMP_ADDR=0x80200000 \
  FW_FDT_PATH=/absolute/path/to/rv64gc-vm/dts/emulator.dtb
```

Set `LLVM` and `LD` as needed for your toolchain. The firmware should be loaded
at `0x80000000`; a next-stage payload must be available at `0x80200000` if you
want execution to continue past OpenSBI's banner.

## Emulated address map

| Address range | Device | Notes |
| --- | --- | --- |
| `0x02000000`–`0x0200ffff` | CLINT-compatible device | Software interrupt, timer compare, and time registers |
| `0x10000000`–`0x100000ff` | UART | 16550-style byte registers; transmitted characters go to stdout |
| `0x80000000`–`0x87ffffff` | RAM | 128 MiB |

These ranges are also described in the example device tree.

## Limitations

- The runner loads raw binaries at fixed addresses and does not parse ELF files
  or accept configurable load/entry addresses.
- The runner does not load an initrd or root filesystem; reaching userspace
  requires a root filesystem embedded in the kernel or provided by a future
  storage/initrd implementation.
- Virtual-memory translation supports Sv39, Sv48, and Sv57 with hardware-managed
  accessed/dirty PTE bits, but there is no TLB. `SFENCE.VMA` is currently
  treated as a no-op, and `WFI` returns immediately.
- The CLINT model advances `mtime` once per emulated instruction cycle and
  delivers machine timer and software interrupts; it does not model a
  real-time `mtime` frequency or external interrupts.
- Instruction, CSR, privilege, and device coverage is incomplete. Passing the
  included tests does not imply ISA compliance.

## Opensbi Snapshot
<img width="638" height="964" alt="image" src="https://github.com/user-attachments/assets/a6282ba0-f174-4352-b6a0-3b11f0f19541" />

## Linux Snapshot
<img width="1049" height="1003" alt="image" src="https://github.com/user-attachments/assets/c5306aa6-e63b-4207-ae1d-9a0be4ab270e" />

