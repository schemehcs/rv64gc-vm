# rv64gc-vm

## OpenSBI generic `fw_jump`

The VM can run a generic OpenSBI `fw_jump` image through its startup banner.
This path provides 128 MiB of RAM at `0x80000000`, a generated device tree,
and an 8250-compatible UART at `0x10000000`. OpenSBI is given hart ID 0 and
stops after it reports the UART console.

Build OpenSBI v1.4 with a RISC-V cross-toolchain from the OpenSBI checkout:

```sh
make PLATFORM=generic CROSS_COMPILE=riscv64-unknown-elf- \
  PLATFORM_RISCV_XLEN=64 \
  PLATFORM_RISCV_ISA=rv64ima_zicsr_zifencei \
  PLATFORM_RISCV_ABI=lp64 \
  FW_JUMP=y \
  FW_TEXT_START=0x80000000 \
  FW_JUMP_ADDR=0x80200000 \
  FW_JUMP_FDT_ADDR=0x87f00000
```

The cross-linker must support the PIE/linker-script options required by that
OpenSBI release. Then run the resulting raw firmware image from this project:

```sh
cargo run --release -- /path/to/opensbi/build/platform/generic/firmware/fw_jump.bin --opensbi
```

Use `--max-instructions N` to change the default 10-million-instruction banner
timeout. The FDT address used when building `fw_jump` must match the VM's
configured address.

## Linux boot experiment

The VM has an experimental Linux boot path with Sv39 translation, CLINT/PLIC
models, initramfs loading, and interactive UART input. The positional image is
the OpenSBI `fw_jump` binary; pass a Linux `Image` and CPIO initramfs as well:

```sh
cargo run --release -- /path/to/fw_jump.bin --opensbi \
  --linux-kernel /path/to/Image \
  --initramfs /path/to/initramfs.cpio
```

`--max-instructions N` bounds a run for smoke testing. The guest FDT supplies
`console=ttyS0,115200 earlycon=sbi init=/init`, a 10 MHz timebase, CLINT, PLIC,
UART interrupt information, and `mmu-type = "riscv,sv39"`. The MMU property is
required so OpenSBI leaves the boot hart enabled in the FDT it passes to Linux.
Linux 6.12.1 has been verified through initramfs PID 1; the sample shell in
[`guest/init.c`](guest/init.c) supports `help`, `uname`, `echo TEXT`, and
`exit`. `exit` reports that PID 1 cannot exit. The banner-only mode retains
its simpler FDT and remains independently testable.

## Privileged and CSR support

The VM models selected machine and supervisor CSRs, privilege checks,
synchronous traps and interrupts, `MRET`/`SRET`, `WFI`, `SFENCE.VMA`,
`FENCE.I`, Sv39, and the A extension atomic operations. This subset is not a
complete privileged-architecture implementation.
