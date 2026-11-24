use std::collections::HashMap;

const FDT_MAGIC: u32 = 0xd00d_feed;
const FDT_BEGIN_NODE: u32 = 1;
const FDT_END_NODE: u32 = 2;
const FDT_PROP: u32 = 3;
const FDT_END: u32 = 9;
const FDT_HEADER_SIZE: usize = 40;
const FDT_RESERVE_SIZE: usize = 16;
const TIMEBASE_FREQUENCY: u32 = 10_000_000;

struct FdtBuilder {
    structure: Vec<u8>,
    strings: Vec<u8>,
    string_offsets: HashMap<String, u32>,
}

impl FdtBuilder {
    fn new() -> Self {
        Self {
            structure: Vec::new(),
            strings: Vec::new(),
            string_offsets: HashMap::new(),
        }
    }

    fn push_u32(bytes: &mut Vec<u8>, value: u32) {
        bytes.extend_from_slice(&value.to_be_bytes());
    }

    fn push_u64(bytes: &mut Vec<u8>, value: u64) {
        bytes.extend_from_slice(&value.to_be_bytes());
    }

    fn align(bytes: &mut Vec<u8>) {
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
    }

    fn begin_node(&mut self, name: &str) {
        Self::push_u32(&mut self.structure, FDT_BEGIN_NODE);
        self.structure.extend_from_slice(name.as_bytes());
        self.structure.push(0);
        Self::align(&mut self.structure);
    }

    fn end_node(&mut self) {
        Self::push_u32(&mut self.structure, FDT_END_NODE);
    }

    fn string_offset(&mut self, name: &str) -> u32 {
        if let Some(offset) = self.string_offsets.get(name) {
            return *offset;
        }
        let offset = self.strings.len() as u32;
        self.strings.extend_from_slice(name.as_bytes());
        self.strings.push(0);
        self.string_offsets.insert(name.to_owned(), offset);
        offset
    }

    fn property(&mut self, name: &str, value: &[u8]) {
        let name_offset = self.string_offset(name);
        Self::push_u32(&mut self.structure, FDT_PROP);
        Self::push_u32(&mut self.structure, value.len() as u32);
        Self::push_u32(&mut self.structure, name_offset);
        self.structure.extend_from_slice(value);
        Self::align(&mut self.structure);
    }

    fn property_u32(&mut self, name: &str, value: u32) {
        self.property(name, &value.to_be_bytes());
    }

    fn property_u64(&mut self, name: &str, value: u64) {
        self.property(name, &value.to_be_bytes());
    }

    fn property_cells(&mut self, name: &str, values: &[u32]) {
        let mut bytes = Vec::with_capacity(values.len() * 4);
        for value in values {
            bytes.extend_from_slice(&value.to_be_bytes());
        }
        self.property(name, &bytes);
    }

    fn property_string(&mut self, name: &str, value: &str) {
        let mut bytes = Vec::with_capacity(value.len() + 1);
        bytes.extend_from_slice(value.as_bytes());
        bytes.push(0);
        self.property(name, &bytes);
    }

    fn finish(mut self) -> Vec<u8> {
        Self::push_u32(&mut self.structure, FDT_END);
        let struct_offset = FDT_HEADER_SIZE + FDT_RESERVE_SIZE;
        let strings_offset = struct_offset + self.structure.len();
        let total_size = strings_offset + self.strings.len();

        let mut blob = Vec::with_capacity(total_size);
        for value in [
            FDT_MAGIC,
            total_size as u32,
            struct_offset as u32,
            strings_offset as u32,
            FDT_HEADER_SIZE as u32,
            17,
            16,
            0,
            self.strings.len() as u32,
            self.structure.len() as u32,
        ] {
            Self::push_u32(&mut blob, value);
        }
        blob.resize(struct_offset, 0);
        blob.append(&mut self.structure);
        blob.append(&mut self.strings);
        blob
    }
}

fn reg_cells(address: u64, size: u64) -> Vec<u8> {
    let mut value = Vec::with_capacity(16);
    FdtBuilder::push_u64(&mut value, address);
    FdtBuilder::push_u64(&mut value, size);
    value
}

pub fn vm_dtb(ram_base: u64, ram_size: u64) -> Vec<u8> {
    vm_dtb_configured(ram_base, ram_size, None, None, false)
}

pub fn vm_dtb_with_boot(
    ram_base: u64,
    ram_size: u64,
    bootargs: Option<&str>,
    initrd: Option<(u64, u64)>,
) -> Vec<u8> {
    vm_dtb_configured(ram_base, ram_size, bootargs, initrd, true)
}

fn vm_dtb_configured(
    ram_base: u64,
    ram_size: u64,
    bootargs: Option<&str>,
    initrd: Option<(u64, u64)>,
    include_interrupt_devices: bool,
) -> Vec<u8> {
    let mut fdt = FdtBuilder::new();
    fdt.begin_node("");
    fdt.property_string("compatible", "rv64gc-vm");
    fdt.property_string("model", "rv64gc-vm OpenSBI target");
    fdt.property_u32("#address-cells", 2);
    fdt.property_u32("#size-cells", 2);

    fdt.begin_node("chosen");
    fdt.property_string("stdout-path", "/soc/serial@10000000");
    if let Some(bootargs) = bootargs {
        fdt.property_string("bootargs", bootargs);
    }
    if let Some((initrd_start, initrd_end)) = initrd {
        fdt.property_u64("linux,initrd-start", initrd_start);
        fdt.property_u64("linux,initrd-end", initrd_end);
    }
    fdt.end_node();

    fdt.begin_node(&format!("memory@{ram_base:x}"));
    fdt.property_string("device_type", "memory");
    fdt.property("reg", &reg_cells(ram_base, ram_size));
    fdt.end_node();

    fdt.begin_node("cpus");
    fdt.property_u32("#address-cells", 1);
    fdt.property_u32("#size-cells", 0);
    fdt.property_u32("timebase-frequency", TIMEBASE_FREQUENCY);
    fdt.begin_node("cpu@0");
    fdt.property_string("device_type", "cpu");
    fdt.property_string("compatible", "riscv");
    fdt.property_u32("reg", 0);
    fdt.property_string("status", "okay");
    fdt.property_string("riscv,isa", "rv64ima_zicsr_zifencei");
    if include_interrupt_devices {
        fdt.property_string("mmu-type", "riscv,sv39");
    }
    fdt.begin_node("interrupt-controller");
    fdt.property_u32("#interrupt-cells", 1);
    fdt.property("interrupt-controller", &[]);
    fdt.property_string("compatible", "riscv,cpu-intc");
    fdt.property_u32("phandle", 1);
    fdt.property_u32("linux,phandle", 1);
    fdt.end_node();
    fdt.end_node();
    fdt.end_node();

    fdt.begin_node("soc");
    fdt.property_string("compatible", "simple-bus");
    fdt.property_u32("#address-cells", 2);
    fdt.property_u32("#size-cells", 2);
    fdt.property("ranges", &[]);

    if include_interrupt_devices {
        fdt.begin_node("clint@2000000");
        fdt.property_string("compatible", "riscv,clint0");
        fdt.property("reg", &reg_cells(0x0200_0000, 0x1_0000));
        fdt.property_cells("interrupts-extended", &[1, 3, 1, 7]);
        fdt.property_string("status", "okay");
        fdt.end_node();

        fdt.begin_node("plic@c000000");
        fdt.property_string("compatible", "riscv,plic0");
        fdt.property("reg", &reg_cells(0x0c00_0000, 0x40_0000));
        fdt.property("interrupt-controller", &[]);
        fdt.property_u32("#address-cells", 0);
        fdt.property_u32("#interrupt-cells", 1);
        fdt.property_u32("riscv,ndev", 10);
        fdt.property_cells("interrupts-extended", &[1, 11, 1, 9]);
        fdt.property_u32("phandle", 2);
        fdt.property_u32("linux,phandle", 2);
        fdt.property_string("status", "okay");
        fdt.end_node();
    }

    fdt.begin_node("serial@10000000");
    fdt.property_string("compatible", "ns16550a");
    fdt.property("reg", &reg_cells(0x1000_0000, 0x100));
    fdt.property_u32("clock-frequency", 3_686_400);
    fdt.property_u32("current-speed", 115_200);
    fdt.property_u32("reg-shift", 0);
    fdt.property_u32("reg-io-width", 1);
    if include_interrupt_devices {
        fdt.property_u32("interrupt-parent", 2);
        fdt.property_u32("interrupts", 10);
    }
    fdt.property_string("status", "okay");
    fdt.end_node();

    fdt.end_node();
    fdt.end_node();
    fdt.finish()
}

#[cfg(test)]
mod tests {
    use super::{FDT_MAGIC, vm_dtb, vm_dtb_with_boot};

    #[test]
    fn generated_tree_has_valid_header_and_describes_boot_devices() {
        let dtb = vm_dtb(0x8000_0000, 0x0800_0000);
        assert_eq!(u32::from_be_bytes(dtb[0..4].try_into().unwrap()), FDT_MAGIC);
        assert_eq!(
            u32::from_be_bytes(dtb[4..8].try_into().unwrap()) as usize,
            dtb.len()
        );
        assert!(
            dtb.windows(b"ns16550a\0".len())
                .any(|window| window == b"ns16550a\0")
        );
        assert!(
            !dtb.windows(b"riscv,clint0".len())
                .any(|window| window == b"riscv,clint0")
        );
        assert!(
            !dtb.windows(b"riscv,plic0".len())
                .any(|window| window == b"riscv,plic0")
        );
        assert!(
            !dtb.windows(b"mmu-type".len())
                .any(|window| window == b"mmu-type")
        );
        assert!(
            dtb.windows(b"/soc/serial@10000000\0".len())
                .any(|window| window == b"/soc/serial@10000000\0")
        );
    }

    #[test]
    fn linux_tree_includes_bootargs_initrd_and_interrupt_devices() {
        let dtb = vm_dtb_with_boot(
            0x8000_0000,
            0x0800_0000,
            Some("console=ttyS0,115200 init=/init"),
            Some((0x8400_0000, 0x8400_1000)),
        );
        for expected in [
            b"bootargs\0".as_slice(),
            b"console=ttyS0,115200 init=/init\0".as_slice(),
            b"linux,initrd-start\0".as_slice(),
            b"linux,initrd-end\0".as_slice(),
            b"riscv,clint0\0".as_slice(),
            b"riscv,plic0\0".as_slice(),
            b"mmu-type\0".as_slice(),
            b"riscv,sv39\0".as_slice(),
        ] {
            assert!(dtb.windows(expected.len()).any(|window| window == expected));
        }
    }
}
