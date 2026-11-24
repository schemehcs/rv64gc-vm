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

The banner milestone is not a Linux boot: this FDT deliberately does not
advertise a timer or interrupt controller, and the VM does not yet implement
Sv39 translation or complete SBI timer/IPI services. After the banner,
OpenSBI is not handed off to a Linux image.

## Privileged and CSR support

The VM models selected machine and supervisor CSRs, privilege checks,
synchronous traps, `MRET`/`SRET`, `WFI`, `SFENCE.VMA`, `FENCE.I`, and the A
extension atomic operations. This subset is sufficient for the tested OpenSBI
banner path, but is not a complete privileged-architecture implementation.
