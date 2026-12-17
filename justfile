opensbi:
	cargo run -- opensbi/fw_jump.bin
dtc:
	dtc -I dts -O dtb -o dts/emulator.dtb dts/emulator.dts
